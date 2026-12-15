//! A `.wsave` file (spec §20.3): `WSAVE`, the header's length (u32, little
//! endian), the header as JSON, then the body. The header carries the
//! body's size and SHA-256, so a torn or edited file is caught on read.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAGIC: &[u8; 5] = b"WSAVE";
pub const FORMAT_VERSION: u32 = 1;
/// A header is a few hundred bytes; more is not a save file.
const MAX_HEADER: u32 = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContentType {
    Json,
    Bytes,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub format_version: u32,
    pub content_type: ContentType,
    pub schema_version: u32,
    /// Unix seconds.
    pub created: f64,
    pub modified: f64,
    pub body_size: u64,
    pub body_sha256: String,
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn encode(header: &Header, body: &[u8]) -> Vec<u8> {
    let json = serde_json::to_vec(header).unwrap_or_default();
    let mut out = Vec::with_capacity(MAGIC.len() + 4 + json.len() + body.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&json);
    out.extend_from_slice(body);
    out
}

/// The header and body of a sound file, or why it isn't one.
pub fn decode(bytes: &[u8]) -> Result<(Header, &[u8]), String> {
    let rest = bytes
        .strip_prefix(MAGIC)
        .ok_or("not a save file (no WSAVE mark)")?;
    let (len, rest) = rest.split_first_chunk::<4>().ok_or("cut short")?;
    let len = u32::from_le_bytes(*len);
    if len > MAX_HEADER || len as usize > rest.len() {
        return Err("bad header length".into());
    }
    let (json, body) = rest.split_at(len as usize);
    let header: Header =
        serde_json::from_slice(json).map_err(|err| format!("bad header: {err}"))?;
    if header.format_version > FORMAT_VERSION {
        return Err(format!(
            "written by a newer Wavey (format {})",
            header.format_version
        ));
    }
    if body.len() as u64 != header.body_size {
        return Err(format!(
            "body is {} bytes, header says {}",
            body.len(),
            header.body_size
        ));
    }
    if sha256(body) != header.body_sha256 {
        return Err("body does not match its checksum".into());
    }
    Ok((header, body))
}
