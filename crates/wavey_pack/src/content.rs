//! A pack's assets as `wavey://` content and `Wavey.Data`/`Wavey.Assets`
//! see them, the same `Content` a project folder serves in Studio.

use std::io;
use std::sync::Arc;

use wavey_assets::project::{Content, Entry, Kind};

use crate::PackReader;

#[derive(Debug, Clone)]
pub struct PackContent(pub Arc<PackReader>);

impl Content for PackContent {
    fn entries(&self) -> Vec<Entry> {
        self.0
            .manifest()
            .assets
            .iter()
            .filter_map(|asset| {
                Some(Entry {
                    guid: asset.guid.clone(),
                    path: asset.path.clone(),
                    kind: Kind::from_name(&asset.kind)?,
                    size: asset.size,
                    sha256: asset.payload.clone(),
                    readable: asset.readable,
                })
            })
            .collect()
    }

    fn read(&self, guid: &str, key: Option<&str>) -> io::Result<Vec<u8>> {
        self.0.asset(guid, key).map_err(io_error)
    }

    fn roblox_id(&self, id: u64) -> Option<io::Result<Vec<u8>>> {
        self.0.roblox_id(id).map(|read| read.map_err(io_error))
    }

    fn roblox_native(&self, path: &str) -> Option<io::Result<Vec<u8>>> {
        self.0
            .roblox_native(path)
            .map(|read| read.map_err(io_error))
    }
}

fn io_error(err: crate::Error) -> io::Error {
    match err {
        crate::Error::Io(err) => err,
        err @ crate::Error::Invalid(_) => io::Error::new(io::ErrorKind::NotFound, err),
        err => io::Error::new(io::ErrorKind::InvalidData, err),
    }
}
