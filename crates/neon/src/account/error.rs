use std::{io, path::PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("the environment variable {variable} is not set")]
    NoDirectory { variable: &'static str },

    #[error("cannot read {path}")]
    Read { path: PathBuf, source: io::Error },

    #[error("cannot write {path}")]
    Write { path: PathBuf, source: io::Error },

    #[error("cannot set aside {path}")]
    SetAside { path: PathBuf, source: io::Error },

    #[error("cannot access the accounts key {path}")]
    Key { path: PathBuf, source: io::Error },

    #[error("the accounts file is not in the expected format")]
    BadFormat,

    #[error("the accounts could not be encrypted")]
    Encrypt,

    #[error("the accounts file could not be decrypted with the stored key")]
    Decrypt,

    #[error("the accounts file is not valid data")]
    Parse { source: serde_json::Error },
}

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("network error during {stage}")]
    Http {
        stage: &'static str,
        source: Box<ureq::Error>,
    },

    #[error("{stage} returned status {code}")]
    Status { stage: &'static str, code: u16 },

    #[error("too many sign-ins, wait a few minutes ({stage})")]
    RateLimited { stage: &'static str },

    #[error("could not read the {stage} response")]
    Body {
        stage: &'static str,
        source: Box<ureq::Error>,
    },

    #[error("could not parse the {stage} response")]
    Json {
        stage: &'static str,
        source: serde_json::Error,
    },

    #[error("the {stage} response is missing {field}")]
    MissingField {
        stage: &'static str,
        field: &'static str,
    },

    #[error("sign-in was declined")]
    DeviceDeclined,

    #[error("the sign-in code expired before it was approved")]
    DeviceExpired,

    #[error("this Microsoft account has no Xbox profile")]
    NoXboxAccount,

    #[error("Xbox Live is not available in this account's country")]
    XboxUnavailable,

    #[error("this account needs an adult's approval on Xbox")]
    AgeRestricted,

    #[error("the saved sign-in is no longer valid")]
    RefreshRejected,

    #[error("this account does not own Minecraft")]
    NoMinecraft,

    #[error("the cookies did not return a sign-in token")]
    CookieRejected,

    #[error("sign-in was cancelled")]
    Cancelled,
}
