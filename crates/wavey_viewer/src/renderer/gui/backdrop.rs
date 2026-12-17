//! The blurred frame a `UIBlur` shows: the finished 3D frame copied before
//! the overlay is drawn, then halved level by level with a 4-tap tent, so
//! `gui.wgsl` can read any strength off one mip chain.
//!
//! shortcut: the copy is taken once, before any GUI is drawn, so a blur
//! shows the world behind it but not other GUI under it; split the overlay
//! pass at each blur if games need blur-over-UI.

use super::super::texture;

/// Levels below the full frame: enough for `Heavy` at 4K.
const LEVELS: u32 = 7;

const SHADER: &str = r"
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Out;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

// Four bilinear taps one source texel out: a tent over 4x4 source texels.
@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    let d = 1.0 / vec2<f32>(textureDimensions(source));
    return 0.25 * (
        textureSampleLevel(source, source_sampler, in.uv + vec2<f32>(-d.x, -d.y), 0.0) +
        textureSampleLevel(source, source_sampler, in.uv + vec2<f32>(d.x, -d.y), 0.0) +
        textureSampleLevel(source, source_sampler, in.uv + vec2<f32>(-d.x, d.y), 0.0) +
        textureSampleLevel(source, source_sampler, in.uv + vec2<f32>(d.x, d.y), 0.0));
}
";

pub(super) struct Backdrop {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    module: wgpu::ShaderModule,
    built: Option<Built>,
}

/// Everything sized to one target.
struct Built {
    size: (u32, u32),
    format: wgpu::TextureFormat,
    texture: wgpu::Texture,
    pipeline: wgpu::RenderPipeline,
    /// Level `n`'s render view and the bind group reading level `n - 1`.
    steps: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
    /// Every level, for the GUI pass.
    group: wgpu::BindGroup,
}

impl Backdrop {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        Self {
            layout: texture::layout(device),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("waveyview backdrop"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            module: device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("waveyview backdrop"),
                source: wgpu::ShaderSource::Wgsl(SHADER.into()),
            }),
            built: None,
        }
    }

    /// Copies `target` as it stands and blurs it down; `None` where the
    /// target cannot be copied from, which leaves every blur out.
    pub(super) fn capture(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
    ) -> Option<&wgpu::BindGroup> {
        if !target.usage().contains(wgpu::TextureUsages::COPY_SRC) || target.sample_count() != 1 {
            return None;
        }
        let size = (target.width(), target.height());
        if self
            .built
            .as_ref()
            .is_none_or(|built| built.size != size || built.format != target.format())
        {
            self.built = Some(self.build(device, size, target.format()));
        }
        let built = self.built.as_ref()?;
        encoder.copy_texture_to_texture(
            target.as_image_copy(),
            built.texture.as_image_copy(),
            target.size(),
        );
        for (view, source) in &built.steps {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("waveyview backdrop"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&built.pipeline);
            pass.set_bind_group(0, source, &[]);
            pass.draw(0..3, 0..1);
        }
        Some(&built.group)
    }

    fn build(&self, device: &wgpu::Device, size: (u32, u32), format: wgpu::TextureFormat) -> Built {
        let levels = (1 + LEVELS).min(32 - size.0.min(size.1).max(1).leading_zeros());
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("waveyview backdrop"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let level = |n: u32| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: n,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let group = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("waveyview backdrop"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        let steps = (1..levels)
            .map(|n| (level(n), group(&level(n - 1))))
            .collect();
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("waveyview backdrop"),
            bind_group_layouts: &[Some(&self.layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("waveyview backdrop"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Built {
            size,
            format,
            group: group(&texture.create_view(&Default::default())),
            texture,
            pipeline,
            steps,
        }
    }
}
