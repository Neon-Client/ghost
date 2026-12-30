use neon_jvm::JvmError;
use neon_sdk::SdkError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum InputError {
    #[error(transparent)]
    Jvm(#[from] JvmError),

    #[error(transparent)]
    Sdk(#[from] SdkError),
}

impl From<jni::errors::Error> for InputError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Jvm(error.into())
    }
}
