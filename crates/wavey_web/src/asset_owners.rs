//! Whose assets a game may open as an `EditableMesh` or `EditableImage`.
//! Roblox lets `CreateEditableMeshAsync` and `CreateEditableImageAsync` load
//! an asset owned by the experience's owner; without a Roblox account, that
//! owner (from the public games listing) is the only one Wavey can name.

use crate::client::Client;
use crate::error::WebError;
use crate::Owner;

/// The users and groups whose assets may be opened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetOwners {
    pub users: Vec<u64>,
    pub groups: Vec<u64>,
}

impl AssetOwners {
    fn add(&mut self, owner: Owner) {
        let (list, id) = match owner {
            Owner::User(id) => (&mut self.users, id),
            Owner::Group(id) => (&mut self.groups, id),
        };
        if !list.contains(&id) {
            list.push(id);
        }
    }
}

impl Client {
    /// The owner of `universe` (none for 0, a place never published).
    pub fn asset_owners(&self, universe: u64) -> Result<AssetOwners, WebError> {
        let mut owners = AssetOwners::default();
        if universe != 0 {
            owners.add(self.experience_creator(universe)?);
        }
        Ok(owners)
    }
}
