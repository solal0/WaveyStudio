//! Several [`Slots`] buffers under one instance index: a pass's batches,
//! keyed by whatever decides which batch an instance draws in (its unit
//! shape, its mesh asset, its mesh-and-skin), with the entry points a
//! single-instance edit needs, [`Keyed::sync`], [`Keyed::remove`], and
//! the [`Keyed::flush`] a frame runs before reading what they wrote.

use std::collections::HashMap;

use bytemuck::Pod;
use wavey_dom::Ref;

use wgpu::util::DeviceExt;

use super::{Roster, Slots};

/// The most bytes of records [`Keyed::add_groups`] puts in one buffer.
const SHARED_BYTES: usize = 64 << 20;

/// One batch: its key, whatever else drawing it needs (a file mesh's
/// geometry; nothing for a unit shape), and its instances.
pub(in crate::renderer) struct Group<K, G, T: Pod, S: Copy, Id = Ref> {
    pub(in crate::renderer) key: K,
    pub(in crate::renderer) extra: G,
    pub(in crate::renderer) slots: Slots<T, S, Id>,
}

/// The batches of one pass. A group is never dropped once made, even when
/// its last instance leaves, an empty batch draws nothing and costs one
/// small buffer, and keeping it means group positions are stable enough to
/// index by.
pub(in crate::renderer) struct Keyed<K, G, T: Pod, S: Copy, Id = Ref> {
    groups: Vec<Group<K, G, T, S, Id>>,
    /// Which group, and which slot in it, holds each instance's record, by
    /// whatever identifies one to this pass (see [`Roster`]'s own `Id`).
    index: HashMap<Id, (usize, u32)>,
    /// Which group each key is, so an instance finds its batch without a
    /// walk over all of them (a city has tens of thousands of meshes).
    positions: HashMap<K, usize>,
    label: &'static str,
}

impl<K: Eq + std::hash::Hash + Clone, G, T: Pod, S: Copy, Id: Copy + Eq + std::hash::Hash>
    Keyed<K, G, T, S, Id>
{
    pub(in crate::renderer) fn new(label: &'static str) -> Self {
        Keyed {
            groups: Vec::new(),
            index: HashMap::new(),
            positions: HashMap::new(),
            label,
        }
    }

    /// Adds a batch built up front (see the callers' `new`), indexing every
    /// instance already in it.
    pub(in crate::renderer) fn add_group(
        &mut self,
        device: &wgpu::Device,
        key: K,
        extra: G,
        roster: Roster<T, S, Id>,
    ) {
        let slots = Slots::new(device, self.label, roster);
        self.push_group(key, extra, slots);
    }

    /// Whether a batch keyed `key` exists.
    /// [`Keyed::add_group`] for many batches at once, their records
    /// uploaded together in as few buffers as fit (see [`Slots::shared`]).
    pub(in crate::renderer) fn add_groups(
        &mut self,
        device: &wgpu::Device,
        groups: Vec<(K, G, Roster<T, S, Id>)>,
    ) {
        // A batch with no records is a buffer of its own, as one built alone.
        let (empty, mut filled): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|(_, _, roster)| roster.len() == 0);
        let per_buffer = (SHARED_BYTES / std::mem::size_of::<T>().max(1)).max(1);
        while !filled.is_empty() {
            let (mut taken, mut records) = (0, 0);
            while taken < filled.len()
                && (taken == 0 || records + filled[taken].2.len() <= per_buffer)
            {
                records += filled[taken].2.len();
                taken += 1;
            }
            let rest = filled.split_off(taken);
            let raw: Vec<T> = filled
                .iter()
                .flat_map(|(_, _, roster)| roster.raw().iter().copied())
                .collect();
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(self.label),
                contents: bytemuck::cast_slice(&raw),
                usage: super::USAGE,
            });
            let (heads, rosters): (Vec<_>, Vec<_>) = filled
                .into_iter()
                .map(|(key, extra, roster)| ((key, extra), roster))
                .unzip();
            let shared = Slots::shared(&buffer, self.label, rosters);
            for ((key, extra), slots) in heads.into_iter().zip(shared) {
                self.push_group(key, extra, slots);
            }
            filled = rest;
        }
        for (key, extra, roster) in empty {
            self.add_group(device, key, extra, roster);
        }
    }

    fn push_group(&mut self, key: K, extra: G, slots: Slots<T, S, Id>) {
        let position = self.groups.len();
        self.positions.entry(key.clone()).or_insert(position);
        for (offset, &id) in slots.ids().iter().enumerate() {
            self.index.insert(id, (position, offset as u32));
        }
        self.groups.push(Group { key, extra, slots });
    }

    pub(in crate::renderer) fn has_group(&self, key: &K) -> bool {
        self.positions.contains_key(key)
    }

    pub(in crate::renderer) fn groups(&self) -> &[Group<K, G, T, S, Id>] {
        &self.groups
    }

    /// Takes the batches apart, for a scene rebuild that keeps each one's
    /// payload, a file mesh's vertex buffers, wherever the new scene asks
    /// for the same key again (see `renderer::rebuild`). The instances go
    /// with the old scene; nothing of them is worth keeping.
    pub(in crate::renderer) fn into_groups(self) -> Vec<Group<K, G, T, S, Id>> {
        self.groups
    }

    /// Brings this pass in line with one instance's new state: `wanted` is
    /// the batch it belongs in now and the record to hold there, or `None`
    /// when it no longer belongs in this pass at all. Whichever batch held
    /// it before is left consistent either way, rewritten in place if it is
    /// still the right one, or vacated if not.
    ///
    /// `extra` is asked for a new batch's payload only when the instance
    /// lands in a key no batch has yet; `None` from it means the batch could
    /// not be built (a mesh this renderer never uploaded), and the instance
    /// is left out, the `false` return is the caller's cue to fall back to
    /// a full reload.
    pub(in crate::renderer) fn sync(
        &mut self,
        device: &wgpu::Device,
        id: Id,
        wanted: Option<(K, T, S)>,
        extra: impl FnOnce(&K) -> Option<G>,
    ) -> bool {
        let held = self.index.get(&id).copied();
        match (held, wanted) {
            (Some((position, offset)), Some((key, raw, side)))
                if self.groups[position].key == key =>
            {
                self.groups[position].slots.set(offset, raw, side);
                true
            }
            (Some(_), Some(wanted)) => {
                self.remove(id);
                self.insert(device, id, wanted, extra)
            }
            (Some(_), None) => {
                self.remove(id);
                true
            }
            (None, Some(wanted)) => self.insert(device, id, wanted, extra),
            (None, None) => true,
        }
    }

    /// Takes `id` out of whichever batch holds it; a no-op if none does.
    pub(in crate::renderer) fn remove(&mut self, id: Id) {
        let Some((position, offset)) = self.index.remove(&id) else {
            return;
        };
        if let Some(moved) = self.groups[position].slots.swap_remove(offset) {
            self.index.insert(moved, (position, offset));
        }
    }

    /// Uploads what every batch's edits left owed to its buffer, see
    /// [`Slots::flush`].
    pub(in crate::renderer) fn flush(&mut self, queue: &wgpu::Queue) {
        for group in &mut self.groups {
            group.slots.flush(queue);
        }
    }

    fn insert(
        &mut self,
        device: &wgpu::Device,
        id: Id,
        (key, raw, side): (K, T, S),
        extra: impl FnOnce(&K) -> Option<G>,
    ) -> bool {
        let position = match self.positions.get(&key).copied() {
            Some(position) => position,
            None => {
                let Some(extra) = extra(&key) else {
                    return false;
                };
                self.add_group(device, key, extra, Roster::default());
                self.groups.len() - 1
            }
        };
        let offset = self.groups[position].slots.push(device, id, raw, side);
        self.index.insert(id, (position, offset));
        true
    }
}
