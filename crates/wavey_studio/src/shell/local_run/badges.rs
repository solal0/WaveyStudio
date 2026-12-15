//! The badges the People list shows by a name: the experience owner's and
//! the verified badge. Wavey has no accounts, so a local run gives none;
//! the core GUI still draws them for a game that sets its own.

use std::collections::HashSet;

/// Who gets a badge in this run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Badges {
    pub(crate) owners: HashSet<i64>,
    pub(crate) verified: HashSet<i64>,
}
