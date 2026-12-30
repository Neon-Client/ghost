use neon_jvm::JvmError;
use neon_sdk::{MappingFlavor, SdkError};
use thiserror::Error;

use crate::{input::InputError, render::RenderError};

#[derive(Debug, Error)]
pub enum BootstrapError {
    #[error(transparent)]
    Jvm(#[from] JvmError),

    #[error(transparent)]
    Sdk(#[from] SdkError),

    #[error(transparent)]
    Render(#[from] RenderError),

    #[error(transparent)]
    Input(#[from] InputError),

    #[error("the game matches no supported version")]
    UnsupportedGame,

    #[error("the 1.8.9 backend does not support {flavor:?} mappings")]
    UnsupportedMappings { flavor: MappingFlavor },
}

impl From<jni::errors::Error> for BootstrapError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Jvm(error.into())
    }
}
