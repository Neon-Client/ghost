use neon_jvm::JvmError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SdkError {
    #[error("no backend has been installed")]
    BackendNotInstalled,

    #[error("a backend is already installed")]
    BackendAlreadyInstalled,

    #[error(transparent)]
    Jvm(#[from] JvmError),

    #[error("{member} was unexpectedly null")]
    UnexpectedNull { member: &'static str },

    #[error("native library {library} is not available")]
    LibraryMissing { library: &'static str },

    #[error("symbol {symbol} is missing from {library}")]
    SymbolMissing {
        library: &'static str,
        symbol: &'static str,
    },

    #[error("the window system rejected an input event")]
    InputRejected,

    #[error("{uuid} is not a valid account UUID")]
    InvalidUuid { uuid: String },

    #[error("LWJGL key {key} has no native key code")]
    UnmappedKey { key: i32 },
}

impl From<jni::errors::Error> for SdkError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Jvm(error.into())
    }
}
