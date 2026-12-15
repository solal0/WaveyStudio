//! wavey: the Wavey mesh payload (spec §7.5, AUD-15 option b): what the
//! importers write for a glTF, OBJ or FBX mesh. A small format Wavey owns
//! and versions, read into the same [`Mesh`] as a Roblox `.mesh`, so the
//! renderer and physics take it unchanged.
//!
//! Layout, little-endian:
//!
//! ```text
//! "wavey mesh\n"        11-byte magic
//! u16 version            FORMAT_VERSION
//! u32 vertex count, u32 triangle count
//! vertices: position f32×3, normal f32×3, uv f32×2 (top-left origin), color u8×4
//! triangles: u32×3, counter-clockwise
//! ```

use crate::error::MeshError;
use crate::mesh::{Mesh, Vertex};

pub const MAGIC: &[u8; 11] = b"wavey mesh\n";
/// The newest payload this build reads and the one it writes.
pub const FORMAT_VERSION: u16 = 1;
/// Mesh versions are Roblox's header numbers; a Wavey mesh reports this.
pub const VERSION: (u8, u8) = (0, 1);

const HEADER: usize = MAGIC.len() + 2 + 4 + 4;
const VERTEX: usize = 4 * 8 + 4;

/// Whether `bytes` start like a Wavey mesh.
pub fn is_wavey(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// `vertices` and `triangles` as a Wavey mesh payload. Same input, same
/// bytes.
pub fn write(vertices: &[Vertex], triangles: &[[u32; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + vertices.len() * VERTEX + triangles.len() * 12);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&(vertices.len() as u32).to_le_bytes());
    out.extend_from_slice(&(triangles.len() as u32).to_le_bytes());
    for v in vertices {
        for f in v.position.iter().chain(&v.normal).chain(&v.uv) {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&v.color);
    }
    for t in triangles {
        for i in t {
            out.extend_from_slice(&i.to_le_bytes());
        }
    }
    out
}

/// Reads a Wavey mesh payload.
pub(crate) fn parse(bytes: &[u8]) -> Result<Mesh, MeshError> {
    if bytes.len() < HEADER {
        return Err(MeshError::TooShort {
            expected: HEADER,
            actual: bytes.len(),
        });
    }
    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or_default());
    let version = u16_at(MAGIC.len());
    if version > FORMAT_VERSION {
        return Err(MeshError::UnsupportedVersion {
            major: 0,
            minor: version.min(255) as u8,
        });
    }
    let vertex_count = u32_at(MAGIC.len() + 2) as usize;
    let triangle_count = u32_at(MAGIC.len() + 6) as usize;
    let expected = vertex_count
        .checked_mul(VERTEX)
        .and_then(|v| triangle_count.checked_mul(12).map(|t| (v, t)))
        .and_then(|(v, t)| HEADER.checked_add(v)?.checked_add(t))
        .unwrap_or(usize::MAX);
    if bytes.len() < expected {
        return Err(MeshError::TooShort {
            expected,
            actual: bytes.len(),
        });
    }
    let f32_at = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or_default());
    let vertices = (0..vertex_count)
        .map(|i| {
            let at = HEADER + i * VERTEX;
            let f = |k: usize| f32_at(at + k * 4);
            Vertex {
                position: [f(0), f(1), f(2)],
                normal: [f(3), f(4), f(5)],
                uv: [f(6), f(7)],
                color: bytes[at + 32..at + 36].try_into().unwrap_or([255; 4]),
            }
        })
        .collect();
    let base = HEADER + vertex_count * VERTEX;
    let faces: Vec<[u32; 3]> = (0..triangle_count)
        .map(|i| {
            let at = base + i * 12;
            [u32_at(at), u32_at(at + 4), u32_at(at + 8)]
        })
        .collect();
    Mesh::assemble(VERSION, vertices, &faces, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(x: f32) -> Vertex {
        Vertex {
            position: [x, 2.0, 3.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.5, 0.25],
            color: [1, 2, 3, 4],
        }
    }

    #[test]
    fn round_trips_through_parse() {
        let vertices = [vertex(0.0), vertex(1.0), vertex(-1.0)];
        let bytes = write(&vertices, &[[0, 1, 2]]);
        let mesh = crate::parse(&bytes).unwrap();
        assert_eq!(mesh.vertices, vertices);
        assert_eq!(mesh.indices, vec![0, 1, 2]);
        assert_eq!(mesh.version, VERSION);
        assert_eq!(mesh.bounds.min[0], -1.0);
        assert_eq!(write(&vertices, &[[0, 1, 2]]), bytes);
    }

    #[test]
    fn short_or_bad_input_is_an_error() {
        let bytes = write(&[vertex(0.0)], &[[0, 0, 0]]);
        assert!(crate::parse(&bytes[..bytes.len() - 1]).is_err());
        let bad = write(&[vertex(0.0)], &[[0, 0, 5]]);
        assert!(crate::parse(&bad).is_err());
        let mut newer = bytes.clone();
        newer[MAGIC.len()] = 9;
        assert!(crate::parse(&newer).is_err());
    }
}
