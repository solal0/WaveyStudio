//! What Play (local)'s loading screen says of the experience: the place
//! file's name, and the player as creator when they have an account (the
//! noob has none). The card gets no icon, so Wavey Studio's logo stands in.

use std::path::Path;
use std::sync::Arc;

use super::avatars::Player;
use crate::workspace_view::core_gui::loading::Card;

/// The card for the place at `path` played by `player`.
pub(super) fn resolve(path: &Path, player: &Player) -> Arc<Card> {
    let (name, creator) = card_text(path, player);
    Arc::new(Card::new(name, creator, None))
}

/// The file's name and the player (none for a noob).
fn card_text(path: &Path, player: &Player) -> (String, Option<(String, bool)>) {
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let creator = (player.user_id > 0).then(|| (player.name.clone(), false));
    (name, creator)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(user_id: i64) -> Player {
        Player {
            user_id,
            name: "Builder".into(),
            character: None,
            note: String::new(),
        }
    }

    #[test]
    fn the_card_shows_the_file_and_the_player() {
        let path = Path::new("/places/My Obby.rbxl");
        assert_eq!(
            card_text(path, &player(5)),
            ("My Obby".to_owned(), Some(("Builder".to_owned(), false)))
        );
        assert_eq!(card_text(path, &player(-1)).1, None);
    }
}
