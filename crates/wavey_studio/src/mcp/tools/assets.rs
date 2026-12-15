//! The asset and content-generation tools: searching the Creator Store,
//! inserting an asset by id, importing a model file or free kit model
//! (ours), keeping a local image, and the AI generation tools, whose
//! backend Roblox keeps to Studio.
//!
//! Search and download go to Roblox's public, anonymous endpoints (the
//! Toolbox's search and asset delivery), off the UI thread: a lookup as
//! [`Session::deferred`] work, an insert as [`Session::inserting`], whose
//! download the shell grafts into the place. Wavey keeps no key and signs
//! in nowhere, so what needed an account (an inventory search, uploading an
//! image as an asset) answers why it can't run.

mod generate;
mod images;
mod import;
mod insert;
mod search;

#[cfg(test)]
mod tests;

use serde_json::Value;
use wavey_web::Client;

use super::Outcome;
use crate::mcp::Session;

pub(crate) use insert::{inserted, read_model, toolbox_fetch, Insertion};

/// `RBX_STUDIO_MCP_ASSETS_MOCK=<http root>` sends every call to a local
/// stand-in for Roblox, for captures and tests.
const MOCK_VARIABLE: &str = "RBX_STUDIO_MCP_ASSETS_MOCK";

/// `None` for a tool this module does not answer.
pub(super) fn run(name: &str, arguments: &Value, session: &mut Session) -> Option<Outcome> {
    Some(match name {
        search::NAME => search::run(arguments, session),
        insert::NAME => insert::run(arguments, session),
        import::NAME => import::run(arguments, session),
        images::UPLOAD => images::upload(),
        images::STORE => images::store(arguments),
        generate::MESH | generate::MATERIAL | generate::PROCEDURAL => generate::refuse(name),
        generate::SEGMENT | generate::TEXTURE => {
            generate::mesh_edit(name, session.dom, &session.selection, arguments)
        }
        generate::WAIT => generate::wait(arguments),
        _ => return None,
    })
}

/// An anonymous client, or one aimed at the mock root.
fn client() -> Client {
    match mock_root() {
        Some(root) => Client::new()
            .with_apis_root(root.clone())
            .with_asset_root(format!("{root}/asset-delivery/v1/asset")),
        None => Client::new(),
    }
}

fn mock_root() -> Option<String> {
    #[cfg(test)]
    if let Some(root) = tests::MOCK_ROOT.with(|root| root.borrow().clone()) {
        return Some(root);
    }
    std::env::var(MOCK_VARIABLE).ok()
}

/// A random version 4 UUID, as Studio's image handles and insert tags carry.
fn uuid() -> String {
    let mut bytes = [0u8; 16];
    // A handle only has to be unique in this session; a failed read of the
    // OS source still leaves the time to tell handles apart.
    if getrandom::fill(&mut bytes).is_err() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        bytes = nanos.to_le_bytes();
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}
