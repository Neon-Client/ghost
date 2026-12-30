use naga::{
    WithSpan,
    back::{glsl, hlsl, spv},
    front::wgsl::ParseError,
    proc::LayoutError,
    valid::ValidationError,
};
use thiserror::Error as ThisError;

#[derive(Debug, ThisError)]
pub enum ShaderError {
    #[error("{name}: WGSL parse failed:\n{message}")]
    Parse {
        name: String,
        message: String,
        #[source]
        source: Box<ParseError>,
    },

    #[error("{name}: validation failed:\n{message}")]
    Validation {
        name: String,
        message: String,
        #[source]
        source: Box<WithSpan<ValidationError>>,
    },

    #[error(
        "{name}: push constant block {block:?} cannot be laid out as an HLSL cbuffer:\n{message}"
    )]
    PushConstantLayout {
        name: String,
        block: String,
        message: String,
        #[source]
        source: Box<WithSpan<ValidationError>>,
    },

    #[error("{name}: type layout failed")]
    Layout {
        name: String,
        #[source]
        source: LayoutError,
    },

    #[error("{name}: SPIR-V output failed for entry point {entry_point:?}")]
    SpvOut {
        name: String,
        entry_point: String,
        #[source]
        source: spv::Error,
    },

    #[error("{name}: GLSL output for {entry_point:?} failed")]
    GlslOut {
        name: String,
        entry_point: String,
        #[source]
        source: glsl::Error,
    },

    #[error("{name}: HLSL output failed")]
    HlslOut {
        name: String,
        #[source]
        source: hlsl::Error,
    },

    #[error("{name}: HLSL output failed for entry point {entry_point:?}")]
    HlslEntryPoint {
        name: String,
        entry_point: String,
        #[source]
        source: hlsl::EntryPointError,
    },

    #[error("{name}: HLSL renamed entry point {entry_point:?} to {hlsl:?}")]
    EntryPointRenamed {
        name: String,
        entry_point: String,
        hlsl: String,
    },

    #[error("{name}: unrecognized naga sampler heap line {line:?}")]
    SamplerHeap { name: String, line: String },

    #[error("{name}: resource {resource:?} uses bind group {group}; only group 0 is supported")]
    UnsupportedBindGroup {
        name: String,
        resource: String,
        group: u32,
    },

    #[error("{name}: resource {resource:?} is a binding array, which SM 5.0 HLSL cannot express")]
    BindingArray { name: String, resource: String },

    #[error(
        "{name}: resource {resource:?} at binding {binding} exceeds the {limit} available {register} registers"
    )]
    RegisterOutOfRange {
        name: String,
        resource: String,
        register: char,
        binding: u32,
        limit: u32,
    },

    #[error(
        "{name}: vertex input at location {location} of {entry_point:?} has a non-numeric type"
    )]
    VertexInputType {
        name: String,
        entry_point: String,
        location: u32,
    },
}
