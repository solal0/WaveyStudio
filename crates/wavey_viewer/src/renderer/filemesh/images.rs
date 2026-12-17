//! The `TextureID` images file meshes are skinned with, deduplicated as batches
//! ask for them.
//!
//! Kept apart from the batches so the images outlive any one quality level: a cap
//! change re-views them (see [`Images::rebind`]) rather than downloading or
//! uploading anything again.

use std::collections::HashMap;
use std::sync::Arc;

use wavey_assets::AssetRef;

use super::super::texture::Uploaded;
use super::pipelines::Skin;
use super::GroupKey;
use crate::scene::Resolved;

/// Everything binding one image needs besides the image: they never vary within a
/// scene, only with the quality level.
#[derive(Clone, Copy)]
pub(super) struct Binding<'a> {
    pub(super) layout: &'a wgpu::BindGroupLayout,
    pub(super) sampler: &'a wgpu::Sampler,
    pub(super) max_size: u32,
}

#[derive(Default)]
pub(super) struct Images {
    slots: HashMap<AssetRef, usize>,
    /// The slot of each image by identity: references the loader answered
    /// with one shared image (identical textures, see `load::resident`) share
    /// one upload. Holding the image keeps its address from being reused.
    shared: HashMap<usize, (Arc<crate::assets::Image>, usize)>,
    uploads: Vec<Uploaded>,
    pub(super) bind_groups: Vec<wgpu::BindGroup>,
    /// GPU bytes uploaded so far, against [`BUDGET`].
    uploaded: u64,
}

/// GPU bytes of mesh textures uploaded at full size. Images are never let go
/// (a quality change re-views them), so a big streamed world, thousands of
/// textures, would otherwise fill the card until the driver gives up (an
/// 8 GB RTX 4060 crashed in `Queue::submit` at 11.7 GB). Past it each new
/// texture is held to half the side of the tier before: 512, 256, then 128.
/// shortcut: a fixed size, not the card's own budget; read that from the
/// adapter (DXGI `QueryVideoMemoryInfo`) if a smaller card still fills up.
const BUDGET: u64 = 2 << 30;

/// The longest side a new texture may have once `uploaded` bytes are in.
fn side_within(uploaded: u64) -> u32 {
    match uploaded {
        u if u < BUDGET => u32::MAX,
        u if u < BUDGET + BUDGET / 3 => 512,
        u if u < BUDGET + BUDGET * 2 / 3 => 256,
        _ => 128,
    }
}

impl Images {
    /// The skin one group key resolves to, or `None` when its texture never
    /// downloaded and the batch has to be dropped.
    pub(super) fn slot(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        binding: Binding<'_>,
        resolved: &Resolved,
        key: &GroupKey,
    ) -> Option<Skin> {
        if let Some(index) = key.appearance {
            return Some(Skin::Appearance(index));
        }
        let Some(reference) = &key.texture else {
            return Some(Skin::Plain);
        };

        let image = resolved.images.get(reference)?;
        if let Some(&slot) = self.slots.get(reference) {
            return Some(Skin::Image(slot));
        }
        let slot = match self.shared.get(&(Arc::as_ptr(image) as usize)) {
            Some((_, slot)) => *slot,
            None => {
                let upload =
                    Uploaded::color_within(device, queue, image, side_within(self.uploaded));
                self.uploaded += upload.bytes();
                self.bind_groups.push(upload.bind(
                    device,
                    binding.layout,
                    binding.sampler,
                    binding.max_size,
                ));
                self.uploads.push(upload);
                let slot = self.bind_groups.len() - 1;
                self.shared
                    .insert(Arc::as_ptr(image) as usize, (image.clone(), slot));
                slot
            }
        };
        self.slots.insert(reference.clone(), slot);
        Some(Skin::Image(slot))
    }

    /// Re-views every image at the new cap, behind a sampler rebuilt at the new
    /// anisotropy.
    pub(super) fn rebind(&mut self, device: &wgpu::Device, binding: Binding<'_>) {
        self.bind_groups = self
            .uploads
            .iter()
            .map(|upload| upload.bind(device, binding.layout, binding.sampler, binding.max_size))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textures_past_the_budget_upload_smaller() {
        assert_eq!(side_within(0), u32::MAX);
        assert_eq!(side_within(BUDGET), 512);
        assert_eq!(side_within(BUDGET + BUDGET / 2), 256);
        assert_eq!(side_within(BUDGET * 2), 128);
    }
}
