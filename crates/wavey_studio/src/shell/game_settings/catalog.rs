//! Every setting the window shows: instance properties of the open place's
//! services ([`LocalField`]), saved with the place file. Wavey keeps no
//! link to a Roblox experience, so the settings Roblox keeps on its own
//! servers (name, access, monetization, places) aren't here.

/// The window's pages, in the order Studio's Experience Settings lists
/// them, each one that has a place setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Tab {
    Communication,
    Permissions,
    Avatar,
    Security,
    /// wavey: the Game Build's name, icon and identity (`build_tab`).
    Build,
}

impl Tab {
    pub(super) const ALL: [Tab; 5] = [
        Tab::Communication,
        Tab::Permissions,
        Tab::Avatar,
        Tab::Security,
        Tab::Build,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Tab::Communication => t!("gamesettings-tab-communication"),
            Tab::Permissions => t!("gamesettings-tab-permissions"),
            Tab::Avatar => t!("gamesettings-tab-avatar"),
            Tab::Security => t!("gamesettings-tab-security"),
            Tab::Build => t!("wavey-gs-tab-build"),
        }
    }

    /// A Lucide glyph's file name, for the sidebar.
    pub(super) fn glyph(self) -> &'static str {
        match self {
            Tab::Communication => "mic",
            Tab::Permissions => "users",
            Tab::Avatar => "person-standing",
            Tab::Security => "shield",
            Tab::Build => "hammer",
        }
    }

    pub(super) fn subtitle(self) -> &'static str {
        match self {
            Tab::Communication => t!("gamesettings-tab-communication-subtitle"),
            Tab::Permissions => t!("gamesettings-tab-permissions-subtitle"),
            Tab::Avatar => t!("gamesettings-tab-avatar-subtitle"),
            Tab::Security => t!("gamesettings-tab-security-subtitle"),
            Tab::Build => t!("wavey-gs-tab-build-subtitle"),
        }
    }
}

mod place;

pub(super) use place::{LocalField, LocalKind, LOCAL_FIELDS};
