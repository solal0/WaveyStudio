//! Home's opening state for screenshot captures, set by environment
//! variables.

/// `RBX_STUDIO_LAUNCHER_PAGE=home|recent`: the page Home opens on.
pub(super) const PAGE_VARIABLE: &str = "RBX_STUDIO_LAUNCHER_PAGE";

/// `RBX_STUDIO_LAUNCHER_FOLDER=<dir>`: New project goes there without the
/// folder picker, a desktop portal a nested test display doesn't have.
pub(super) const FOLDER_VARIABLE: &str = "RBX_STUDIO_LAUNCHER_FOLDER";
