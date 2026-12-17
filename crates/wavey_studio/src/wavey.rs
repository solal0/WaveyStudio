//! wavey: Wavey's product identity (Wavey spec §4.1): the name the editor
//! shows for itself. Translated text takes it from the catalogs instead
//! (`i18n-wavey/`, `build/i18n.rs`).

pub(crate) mod project;

pub(crate) const PRODUCT: &str = "Wavey Studio";

/// Whether Roblox's own services (publishing, Team Create, the Toolbox,
/// cloud settings, Roblox's docs) are offered: only in the `compat` profile
/// (spec §4.2, D-04). In the Wavey profile they are hidden, and the network
/// gate refuses their hosts in any case.
pub(crate) fn roblox_services() -> bool {
    wavey_net::profile() == wavey_net::Profile::Compat
}

/// The extension a new place is saved with: `.wavey` (Wavey's own scene
/// format), or `.rbxl` in the compat profile.
pub(crate) fn scene_extension() -> &'static str {
    if roblox_services() {
        "rbxl"
    } else {
        wavey_binary::wavey::EXTENSION
    }
}

/// A content URI as the editor shows it: Roblox's names, an old Wavey
/// spelling respelled (see `wavey_dom::scheme`), or as stored in the compat
/// profile. Any other text
/// comes back unchanged.
pub(crate) fn shown_uri(text: &str) -> String {
    if roblox_services() {
        text.to_owned()
    } else {
        wavey_dom::scheme::to_wavey(text).into_owned()
    }
}
