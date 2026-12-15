//! The Roblox content a Game Build carries (decision D-24): what the game
//! asks for, as Wavey already kept it on this machine. A build never
//! downloads (spec §10.1); what isn't kept yet is reported, and the game
//! downloads it at its first run if it can.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use wavey_assets::{AssetCache, AssetRef};

#[derive(Debug, Default)]
pub struct Kept {
    pub ids: BTreeMap<u64, Vec<u8>>,
    /// `rbxasset://` paths as asked for.
    pub native: BTreeMap<String, Vec<u8>>,
    /// Asked for, not kept here, and with no Core Content stand-in.
    pub missing: Vec<String>,
}

impl Kept {
    pub fn bytes(&self) -> u64 {
        let ids: usize = self.ids.values().map(Vec::len).sum();
        let native: usize = self.native.values().map(Vec::len).sum();
        (ids + native) as u64
    }
}

/// `seeds` and everything their kept bytes lead to (a model's meshes, a
/// font family's faces), read from `cache`.
pub fn collect(cache: &AssetCache, seeds: BTreeSet<AssetRef>) -> Kept {
    let mut kept = Kept::default();
    let mut seen: BTreeSet<AssetRef> = seeds.iter().cloned().collect();
    let mut queue: VecDeque<AssetRef> = seeds.into_iter().collect();
    while let Some(next) = queue.pop_front() {
        let bytes = match &next {
            AssetRef::Id(id) => cache.get_id(*id),
            AssetRef::Native(path) => cache.get_native(path),
            _ => continue,
        };
        let Some(bytes) = bytes else {
            let core =
                matches!(&next, AssetRef::Native(path) if wavey_core_content::get(path).is_some());
            if !core {
                kept.missing.push(next.uri());
            }
            continue;
        };
        let kind = wavey_assets::sniff(&bytes);
        for found in wavey_sim::offline_pack::nested(&bytes, &kind) {
            if seen.insert(found.clone()) {
                queue.push_back(found);
            }
        }
        match next {
            AssetRef::Id(id) => {
                kept.ids.insert(id, bytes);
            }
            AssetRef::Native(path) => {
                kept.native.insert(path, bytes);
            }
            _ => {}
        }
    }
    kept.missing.sort();
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_content_is_carried_and_the_rest_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let cache = AssetCache::new(Some(dir.path().to_path_buf())).unwrap();
        cache.put_id(7, b"seven").unwrap();
        cache.put_native("textures/x.png", b"x").unwrap();
        let seeds = BTreeSet::from([
            AssetRef::Id(7),
            AssetRef::Id(8),
            AssetRef::Native("textures/x.png".into()),
            // Core Content stands in for it: not missing.
            AssetRef::Native("sky/sun.jpg".into()),
        ]);
        let kept = collect(&cache, seeds);
        assert_eq!(kept.ids.get(&7).map(Vec::as_slice), Some(&b"seven"[..]));
        assert_eq!(kept.native.len(), 1);
        assert_eq!(kept.missing, vec!["rbxassetid://8".to_owned()]);
        assert_eq!(kept.bytes(), 6);
    }
}
