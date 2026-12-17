//! `upload_image` and `store_image`, with Studio's arguments and answers.
//!
//! `upload_image` made each web image a `Decal` asset through Open Cloud,
//! owned by the key's user. Wavey keeps no key and never uploads, so it
//! answers why it can't run.
//!
//! `store_image` uploads nothing: as in Studio, it keeps a local image for
//! this editor session under an `IMAGEID_<uuid>` handle that other tools
//! take as an attached image.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;

use serde_json::Value;

use super::super::{text_argument, Outcome};
use super::uuid;

pub(super) const UPLOAD: &str = "upload_image";
pub(super) const STORE: &str = "store_image";

/// Studio's own limit for a stored image.
const MAX_STORED_BYTES: u64 = 5 * 1024 * 1024;
/// Handles kept; the oldest is forgotten past this, bounding the memory.
const MAX_STORED: usize = 32;
const HANDLE_PREFIX: &str = "IMAGEID_";

/// `store_image`'s images, oldest first.
static STORED: Mutex<VecDeque<(String, Vec<u8>)>> = Mutex::new(VecDeque::new());

/// Making an image asset is an upload to Roblox, which needs an account;
/// Wavey keeps none.
pub(super) fn upload() -> Outcome {
    Err(
        "upload_image is not available in Wavey Studio: it made each image a Roblox asset \
         through Open Cloud, and Wavey keeps no key and never uploads. store_image keeps a \
         local image for this session instead."
            .to_owned(),
    )
}

pub(super) fn store(arguments: &Value) -> Outcome {
    let path = text_argument(arguments, "filePath").unwrap_or_default();
    let refuse = |why: &str| Err(format!("Error loading image: {why}"));
    // Studio reads the file before it looks at the name: a missing `.gif`
    // is unreadable, an existing one is the wrong kind.
    let size = match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => meta.len(),
        _ => return refuse(&format!("File is empty or could not be read: {path}")),
    };
    let extension = Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if !["png", "jpg", "jpeg"].contains(&extension.as_str()) {
        return refuse(&format!(
            "Unsupported image file extension \".{extension}\". Supported: jpg, jpeg, png."
        ));
    }
    if size > MAX_STORED_BYTES {
        return refuse(&format!("File is larger than 5MB: {path}"));
    }
    let Ok(bytes) = std::fs::read(path) else {
        return refuse(&format!("File is empty or could not be read: {path}"));
    };
    let handle = format!("{HANDLE_PREFIX}{}", uuid());
    let mut stored = STORED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if stored.len() == MAX_STORED {
        stored.pop_front();
    }
    stored.push_back((handle.clone(), bytes));
    Ok(Value::String(handle))
}
