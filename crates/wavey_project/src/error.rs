use std::path::PathBuf;

/// Why a project operation failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("{path} is not valid JSON: {message}")]
    Json { path: PathBuf, message: String },

    #[error("{0} is not a Wavey project (no wavey.project.json)")]
    NotAProject(PathBuf),

    #[error("{path}: format {found:?} is not {expected:?}")]
    WrongFormat {
        path: PathBuf,
        found: String,
        expected: &'static str,
    },

    /// Opened read-only instead (spec §5.3: never a silent downgrade).
    #[error("{path} is format version {found}; this Wavey Studio reads up to {supported}")]
    NewerFormat {
        path: PathBuf,
        found: u32,
        supported: u32,
    },

    #[error("{0:?} is not a project-relative path")]
    BadPath(String),

    #[error("{0} already exists")]
    Exists(PathBuf),

    #[error("not enough free space: {needed} bytes needed, {available} available")]
    NoSpace { needed: u64, available: u64 },

    #[error("the project is open read-only")]
    ReadOnly,

    #[error("no asset {0}")]
    NoAsset(String),
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Error {
        let path = path.into();
        move |source| Error::Io { path, source }
    }
}
