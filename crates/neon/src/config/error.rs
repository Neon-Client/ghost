use std::{io, path::PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("the environment variable {variable} is not set")]
    NoDirectory { variable: &'static str },

    #[error("cannot read {path}")]
    Read { path: PathBuf, source: io::Error },

    #[error("cannot write {path}")]
    Write { path: PathBuf, source: io::Error },

    #[error("cannot delete {path}")]
    Delete { path: PathBuf, source: io::Error },

    #[error("cannot list {path}")]
    List { path: PathBuf, source: io::Error },

    #[error("\"{name}\" is not a valid config name")]
    InvalidName { name: String },

    #[error("{path} is not valid JSON")]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
}
