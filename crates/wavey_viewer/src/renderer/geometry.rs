//! The unit meshes every pass instances, uploaded once and shared.
//!
//! A part and the decals painted on it are drawn from the *same* geometry, the
//! decal pass reprojects the part's own surface rather than floating a quad in
//! front of it, so both take their vertex and index buffers from here.

use wgpu::util::DeviceExt;

use super::mesh::{self, Vertex};
use crate::scene::ShapeKind;
use crate::shapes::{self, MeshData};

/// One unit shape's vertex and index buffers.
pub(super) struct Mesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

impl Mesh {
    /// Binds this mesh at slot 0 and draws `instances` copies of it; the caller
    /// owns slot 1 (the instance buffer) and the pipeline.
    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, instances: u32) {
        self.draw_range(pass, 0..instances);
    }

    /// Draws only part of the bound instance buffer. The translucent pass sorts
    /// every shape into one buffer and needs to draw slices of it in order.
    pub(super) fn draw_range(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        instances: std::ops::Range<u32>,
    ) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
        super::submitted::count(self.index_count, instances.clone());
        pass.draw_indexed(0..self.index_count, 0, instances);
    }
}

/// The unit meshes a scene needs, one per [`ShapeKind`] in use.
///
/// A kind nobody instances is never built, which is most of the six in most
/// places.
pub(super) struct Meshes {
    entries: Vec<(ShapeKind, Mesh)>,
}

impl Meshes {
    pub(super) fn new(device: &wgpu::Device, kinds: impl IntoIterator<Item = ShapeKind>) -> Self {
        let mut entries: Vec<(ShapeKind, Mesh)> = Vec::new();
        for kind in kinds {
            if entries.iter().all(|(known, _)| *known != kind) {
                entries.push((kind, build(device, kind)));
            }
        }

        Meshes { entries }
    }

    /// Builds `kind`'s mesh if no part instanced it when the scene loaded,
    /// what a `Part` edited from a box into the place's first ball needs
    /// before any batch can draw it. Nothing to do for a kind already here.
    pub(super) fn ensure(&mut self, device: &wgpu::Device, kind: ShapeKind) {
        if self.get(kind).is_none() {
            self.entries.push((kind, build(device, kind)));
        }
    }

    /// `None` only for a kind that was not among the ones handed to [`new`]
    /// or [`Meshes::ensure`].
    pub(super) fn get(&self, kind: ShapeKind) -> Option<&Mesh> {
        self.entries
            .iter()
            .find(|(known, _)| *known == kind)
            .map(|(_, mesh)| mesh)
    }
}

// These low-poly shapes stay well under `u16::MAX` vertices, so a 16-bit index
// buffer is enough for all of them.
fn build(device: &wgpu::Device, kind: ShapeKind) -> Mesh {
    let (vertices, indices) = match kind {
        ShapeKind::Box => mesh::cube(),
        _ => from_data(shape_data(kind)),
    };

    Mesh {
        vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("waveyview shape vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        }),
        index_count: indices.len() as u32,
        indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("waveyview shape indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        }),
    }
}

fn shape_data(kind: ShapeKind) -> MeshData {
    match kind {
        ShapeKind::Ball => shapes::sphere(),
        ShapeKind::CylinderX => shapes::cylinder_x(),
        ShapeKind::CylinderY => shapes::cylinder_y(),
        ShapeKind::Wedge => shapes::wedge(),
        ShapeKind::CornerWedge => shapes::corner_wedge(),
        ShapeKind::Truss {
            axis,
            segments,
            style,
        } => shapes::oriented(shapes::truss(segments, style), axis),
        // `build` sends Box to the hand-written cube, which keeps its flat
        // per-face normals rather than going through a generator.
        ShapeKind::Box => unreachable!("the cube is not a generated shape"),
    }
}

fn from_data(data: MeshData) -> (Vec<Vertex>, Vec<u16>) {
    let vertices = data
        .positions
        .iter()
        .zip(&data.normals)
        .map(|(&position, &normal)| Vertex::new(position, normal))
        .collect();
    let indices = data
        .indices
        .iter()
        .map(|&index| u16::try_from(index).unwrap_or(0))
        .collect();

    (vertices, indices)
}

/// A buffer a [`Packer`] hands out before it uploads it.
type Shared = std::sync::Arc<std::sync::OnceLock<wgpu::Buffer>>;

fn ready(buffer: wgpu::Buffer) -> Shared {
    std::sync::Arc::new(std::sync::OnceLock::from(buffer))
}

/// One mesh's vertex and index data on the GPU. An unrigged mesh shares a
/// buffer with the other meshes its [`Packer`] took, vertices then indices:
/// DX12 gives every buffer (and the staging copy behind each upload) at
/// least 64 KB, so a streamed city's thousands of small meshes in buffers of
/// their own took more video memory than the card had. A rigged mesh keeps
/// its vertices alone, the buffer the skinning pass writes whole (see
/// `renderer::skinning`).
pub(in crate::renderer) struct MeshBuffers {
    vertices: Shared,
    vertex_offset: u64,
    vertex_bytes: u64,
    indices: Shared,
    index_offset: u64,
}

/// Gathers the meshes of one rebuild into a few large buffers, each
/// uploaded once when full or when the packer is dropped.
pub(in crate::renderer) struct Packer {
    device: wgpu::Device,
    label: &'static str,
    usage: wgpu::BufferUsages,
    pending: Vec<u8>,
    chunk: Shared,
}

/// The bytes a chunk is uploaded at; a bigger mesh is a chunk of its own.
const CHUNK_BYTES: usize = 8 << 20;

impl Packer {
    /// `usage` goes on top of what drawing needs.
    pub(in crate::renderer) fn new(
        device: &wgpu::Device,
        label: &'static str,
        usage: wgpu::BufferUsages,
    ) -> Self {
        Packer {
            device: device.clone(),
            label,
            usage,
            pending: Vec::new(),
            chunk: Shared::default(),
        }
    }

    fn upload(&self, contents: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(self.label),
                contents,
                usage: usage | self.usage,
            })
    }

    fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let buffer = self.upload(
            &self.pending,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::INDEX,
        );
        let _ = self.chunk.set(buffer);
        self.pending.clear();
        self.chunk = Shared::default();
    }
}

impl Drop for Packer {
    fn drop(&mut self) {
        self.flush();
    }
}

impl MeshBuffers {
    /// Takes `vertices` and `indices` into `packer`, apart unless `rigged`.
    /// Not drawable until the packer flushes, which its drop does.
    pub(in crate::renderer) fn new(
        packer: &mut Packer,
        vertices: &[u8],
        indices: &[u32],
        rigged: bool,
    ) -> Self {
        let indices: &[u8] = bytemuck::cast_slice(indices);
        let vertex_bytes = vertices.len() as u64;
        if rigged {
            return MeshBuffers {
                vertices: ready(packer.upload(vertices, wgpu::BufferUsages::VERTEX)),
                vertex_offset: 0,
                vertex_bytes,
                indices: ready(packer.upload(indices, wgpu::BufferUsages::INDEX)),
                index_offset: 0,
            };
        }
        if packer.pending.len() + vertices.len() + indices.len() > CHUNK_BYTES {
            packer.flush();
        }
        // Vertex sizes are whole floats and indices u32, so every offset
        // stays 4-aligned, as vertex and index bindings need.
        let vertex_offset = packer.pending.len() as u64;
        packer.pending.extend_from_slice(vertices);
        packer.pending.extend_from_slice(indices);
        MeshBuffers {
            vertices: packer.chunk.clone(),
            vertex_offset,
            vertex_bytes,
            indices: packer.chunk.clone(),
            index_offset: vertex_offset + vertex_bytes,
        }
    }

    /// Buffers made elsewhere, the indices shared with another mesh's.
    pub(in crate::renderer) fn separate(vertices: wgpu::Buffer, indices: wgpu::Buffer) -> Self {
        MeshBuffers {
            vertex_offset: 0,
            vertex_bytes: vertices.size(),
            vertices: ready(vertices),
            indices: ready(indices),
            index_offset: 0,
        }
    }

    fn buffer(shared: &Shared) -> &wgpu::Buffer {
        shared
            .get()
            .expect("a mesh is drawn after its packer flushed")
    }

    pub(in crate::renderer) fn vertex_slice(&self) -> wgpu::BufferSlice<'_> {
        Self::buffer(&self.vertices)
            .slice(self.vertex_offset..self.vertex_offset + self.vertex_bytes)
    }

    pub(in crate::renderer) fn index_slice(&self) -> wgpu::BufferSlice<'_> {
        Self::buffer(&self.indices).slice(self.index_offset..)
    }

    /// The buffer the vertices sit in, for the skinning pass: only a rigged
    /// mesh's is its alone, which is the only kind that pass writes.
    pub(in crate::renderer) fn vertex_buffer(&self) -> &wgpu::Buffer {
        Self::buffer(&self.vertices)
    }

    /// Re-uploads the vertices in place, when `bytes` is as long as they are.
    pub(in crate::renderer) fn rewrite_vertices(&self, queue: &wgpu::Queue, bytes: &[u8]) {
        if bytes.len() as u64 == self.vertex_bytes {
            queue.write_buffer(Self::buffer(&self.vertices), self.vertex_offset, bytes);
        }
    }
}

#[cfg(test)]
mod mesh_buffer_tests {
    use super::{MeshBuffers, Packer};

    #[test]
    fn unrigged_meshes_share_a_chunk_back_to_back_and_rigged_ones_stand_apart() {
        let (device, _queue) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
        let vertices = [0u8; 36 * 3];
        let mut packer = Packer::new(&device, "t", wgpu::BufferUsages::empty());
        let first = MeshBuffers::new(&mut packer, &vertices, &[0, 1, 2], false);
        let second = MeshBuffers::new(&mut packer, &vertices, &[0, 1, 2], false);
        let rigged = MeshBuffers::new(&mut packer, &vertices, &[0, 1, 2], true);
        assert!(first.vertices.get().is_none(), "uploaded on flush");
        drop(packer);
        assert_eq!(first.vertex_buffer(), second.vertex_buffer());
        assert_eq!(
            (
                first.index_offset,
                second.vertex_offset,
                second.index_offset
            ),
            (108, 120, 228)
        );
        assert_eq!(first.vertex_buffer().size(), 240);
        assert_ne!(rigged.vertex_buffer(), first.vertex_buffer());
        assert_eq!(rigged.vertex_buffer().size(), 108);
    }
}
