//! Anonymous downloads of public Roblox content, for the Roblox content a
//! game uses (spec D-24): asset bytes from asset delivery, thumbnails and
//! icons, avatars, public game listings, user and group names, and the
//! Creator Store's public item facts. Wavey holds no Roblox credentials: no
//! API key and no sign-in, so nothing here writes to Roblox or reads what
//! isn't public. See [`Client`].

mod asset_owners;
mod assets;
mod avatar;
mod client;
mod error;
mod games;
mod parallel;
mod places;
mod retry;
mod store_items;
mod thumbnails;

pub use asset_owners::AssetOwners;
pub use assets::{AssetContent, AssetPresence};
pub use avatar::{AssetType, Avatar, AvatarAsset, AvatarBodyColors, AvatarEmote, AvatarScales};
pub use client::Client;
pub use error::WebError;
pub use games::{Creator, CreatorKind, GameSummary};
pub use places::{
    place_id_from_link, remember_universe_of_place, ExperienceCard, PlaceSummary, UserInfo,
};
pub use retry::rate_limit_waits;
pub use store_items::StoreItem;

/// Who owns an experience or an asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Owner {
    User(u64),
    Group(u64),
}
