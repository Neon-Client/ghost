use neon_jvm::JvmError;
use neon_sdk::SdkError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error(transparent)]
    Jvm(#[from] JvmError),

    #[error(transparent)]
    Sdk(#[from] SdkError),

    #[error(transparent)]
    Render(#[from] neon_render::Error),

    #[error(transparent)]
    Font(#[from] neon_ui::FontError),

    #[error("the game returned a null {handle}")]
    NullHandle { handle: &'static str },

    #[error("the game renders into the unsupported Vulkan format {format}")]
    UnsupportedVulkanFormat { format: i32 },

    #[error("could not close graphics library handle {handle:#x}: {reason:?}")]
    CloseGraphicsLibrary {
        handle: usize,
        reason: Option<String>,
    },
}

impl From<jni::errors::Error> for RenderError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Jvm(error.into())
    }
}
