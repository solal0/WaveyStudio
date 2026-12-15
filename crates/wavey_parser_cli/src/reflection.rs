//! Embedded reflection database for the CLI.

use wavey_reflection::ReflectionDatabase;

/// Returns a reflection database loaded from the API dump bundled in `wavey_reflection`.
pub fn default_reflection_database() -> ReflectionDatabase {
    ReflectionDatabase::embedded()
}
