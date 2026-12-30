use thiserror::Error;

#[derive(Debug, Error)]
pub enum OpenGlError {
    #[error("the handle belongs to another graphics API")]
    ForeignHandle,

    #[error("OpenGL {major}.{minor} is older than the required 3.3")]
    Version { major: u32, minor: u32 },

    #[error("cannot create a {object}: {message}")]
    Create {
        object: &'static str,
        message: String,
    },

    #[error("shader compilation failed: {log}")]
    Compile { log: String },

    #[error("program linking failed: {log}")]
    Link { log: String },

    #[error("{operation} is not supported by the OpenGL backend")]
    Unsupported { operation: &'static str },

    #[error("binding {binding} exceeds the {limit} slots of the OpenGL backend")]
    BindingOutOfRange { binding: u32, limit: u32 },

    #[error("a draw was issued without a pipeline")]
    NoPipeline,
}
