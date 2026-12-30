use thiserror::Error as ThisError;

use crate::{
    backend::Backend,
    buffer::BufferUsage,
    device::GraphicsApi,
    query::TimestampState,
    shader::{ReflectionError, ResourceKind, ShaderStage},
    texture::{Extent3d, Origin3d, TextureAspect, TextureFormat, TextureUsage},
};

pub type Label = Option<String>;

#[derive(Debug, ThisError)]
pub enum Error<B: Backend> {
    #[error(transparent)]
    Resource(#[from] ResourceError),

    #[error(transparent)]
    Texture(#[from] TextureError),

    #[error(transparent)]
    Pipeline(#[from] PipelineError),

    #[error(transparent)]
    Pass(#[from] PassError),

    #[error(transparent)]
    Sampler(#[from] SamplerError),

    #[error(transparent)]
    Timestamp(#[from] TimestampError),

    #[error(transparent)]
    Reflection(#[from] ReflectionError),

    #[error("handle for {actual:?} given to a {expected:?} device")]
    ApiMismatch {
        expected: GraphicsApi,
        actual: GraphicsApi,
    },

    #[error("backend failure")]
    Backend(#[source] B::Error),
}

#[derive(Debug, ThisError)]
pub enum ResourceError {
    #[error("{label:?}: size must be greater than zero")]
    ZeroSize { label: Label },

    #[error("{label:?}: extent {extent:?} has a zero dimension")]
    ZeroExtent { label: Label, extent: Extent3d },

    #[error("{label:?}: usage flags must not be empty")]
    EmptyUsage { label: Label },

    #[error("{label:?}: buffer is missing usage {required:?}")]
    MissingUsage { required: BufferUsage, label: Label },

    #[error("{label:?}: texture is missing usage {required:?}")]
    MissingTextureUsage {
        required: TextureUsage,
        label: Label,
    },

    #[error("{label:?}: buffer is mapped")]
    BufferMapped { label: Label },

    #[error("range offset {offset} + length {len} exceeds size {size}")]
    OutOfBounds { offset: u64, len: u64, size: u64 },

    #[error("{value} is not aligned to {alignment}")]
    Misaligned { value: u64, alignment: u64 },
}

#[derive(Debug, ThisError)]
pub enum TextureError {
    #[error("source format {src:?} does not match destination format {dst:?}")]
    FormatMismatch {
        src: TextureFormat,
        dst: TextureFormat,
    },

    #[error("{format:?} is not a depth format")]
    NotDepthFormat { format: TextureFormat },

    #[error("{format:?} is not a color format")]
    NotColorFormat { format: TextureFormat },

    #[error("a depth state requires a depth format")]
    MissingDepthFormat,

    #[error("aspect {aspect:?} does not match format {format:?}")]
    AspectMismatch {
        format: TextureFormat,
        aspect: TextureAspect,
    },

    #[error("mip level count {count} must be within 1..={max}")]
    InvalidMipLevelCount { count: u32, max: u32 },

    #[error("mip range {base}+{count} exceeds {mip_levels} levels")]
    MipRangeOutOfBounds {
        base: u32,
        count: u32,
        mip_levels: u32,
    },

    #[error("layer range {base}+{count} exceeds {array_layers} layers")]
    LayerRangeOutOfBounds {
        base: u32,
        count: u32,
        array_layers: u32,
    },

    #[error("mip level {mip_level} exceeds {mip_levels} levels")]
    MipLevelOutOfBounds { mip_level: u32, mip_levels: u32 },

    #[error("copy at {origin:?} of {extent:?} exceeds mip extent {mip_extent:?}")]
    CopyOutOfBounds {
        origin: Origin3d,
        extent: Extent3d,
        mip_extent: Extent3d,
    },

    #[error("bytes per row {bytes_per_row} is smaller than the row size {required}")]
    BytesPerRowTooSmall { bytes_per_row: u32, required: u64 },

    #[error("rows per image {rows_per_image} is smaller than the copy height {height}")]
    RowsPerImageTooSmall { rows_per_image: u32, height: u32 },
}

#[derive(Debug, ThisError)]
pub enum PipelineError {
    #[error("{count} color targets exceed the maximum of {max}")]
    TooManyColorTargets { count: usize, max: usize },

    #[error("shader stage {actual:?} where {expected:?} was required")]
    StageMismatch {
        expected: ShaderStage,
        actual: ShaderStage,
    },

    #[error("shader module stage {stage:?} must be exactly one stage")]
    InvalidShaderStage { stage: ShaderStage },

    #[error("SPIR-V does not start with the magic number (found {found:?})")]
    InvalidSpirv { found: Option<u32> },

    #[error("shader module has no HLSL source")]
    EmptyHlsl,

    #[error("shader module has no entry point name")]
    EmptyEntryPoint,

    #[error("no vertex buffer attribute feeds shader location {location}")]
    MissingVertexAttribute { location: u32 },

    #[error("binding {name:?} is declared differently across stages")]
    BindingConflict { name: String },

    #[error("binding slot {binding} is used by both {first:?} and {second:?}")]
    BindingSlotConflict {
        binding: u32,
        first: String,
        second: String,
    },
}

#[derive(Debug, ThisError)]
pub enum PassError {
    #[error("a render pass needs at least one color or depth attachment")]
    NoAttachments,

    #[error("attachment size {actual:?} differs from {expected:?}")]
    AttachmentSizeMismatch {
        expected: (u32, u32),
        actual: (u32, u32),
    },

    #[error("no pipeline is bound")]
    NoPipelineBound,

    #[error("no index buffer is bound")]
    NoIndexBuffer,

    #[error("the bound pipeline has no binding named {name:?}")]
    UnknownBinding { name: String },

    #[error("binding {name:?} is a {expected:?}, not a {actual:?}")]
    BindingKindMismatch {
        name: String,
        expected: ResourceKind,
        actual: ResourceKind,
    },

    #[error("color target {index}: pipeline format {pipeline:?}, attachment format {attachment:?}")]
    ColorTargetMismatch {
        index: usize,
        pipeline: Option<TextureFormat>,
        attachment: Option<TextureFormat>,
    },

    #[error("depth target: pipeline format {pipeline:?}, attachment format {attachment:?}")]
    DepthTargetMismatch {
        pipeline: Option<TextureFormat>,
        attachment: Option<TextureFormat>,
    },

    #[error("viewport {width}x{height} must be positive")]
    InvalidViewport { width: f32, height: f32 },

    #[error("viewport depth range {min}..{max} must lie within 0..=1")]
    InvalidDepthRange { min: f32, max: f32 },

    #[error("draw of {count} elements and {instances} instances is empty")]
    EmptyDraw { count: u32, instances: u32 },

    #[error("dispatch of {x}x{y}x{z} workgroups is empty")]
    EmptyDispatch { x: u32, y: u32, z: u32 },

    #[error("indirect stride {stride} is smaller than the command size {min}")]
    IndirectStrideTooSmall { stride: u32, min: u32 },

    #[error("push constant stages {stages:?} are not covered at offset {offset} length {len}")]
    PushConstantStagesUncovered {
        stages: ShaderStage,
        offset: u32,
        len: u32,
    },

    #[error(
        "push constant stages {stages:?} must include every overlapping range stage {required:?}"
    )]
    PushConstantStagesIncomplete {
        stages: ShaderStage,
        required: ShaderStage,
    },
}

#[derive(Debug, ThisError)]
pub enum SamplerError {
    #[error("sampler lod range {min}..{max} is invalid")]
    InvalidLodRange { min: f32, max: f32 },

    #[error("sampler anisotropy {value} must be at least 1")]
    InvalidAnisotropy { value: u16 },
}

#[derive(Debug, ThisError)]
pub enum TimestampError {
    #[error("the device does not support timestamp queries")]
    Unsupported,

    #[error("timestamp pool count {count} must be at least two")]
    CountTooSmall { count: u32 },

    #[error("timestamp index {index} exceeds pool count {count}")]
    IndexOutOfBounds { index: u32, count: u32 },

    #[error("timestamp writes use index {index} for both beginning and end")]
    IndicesEqual { index: u32 },

    #[error("timestamp pool is {state:?}; read it back before resetting")]
    PoolBusy { state: TimestampState },

    #[error("timestamp pool is {state:?}; reset it before recording")]
    NotRecording { state: TimestampState },

    #[error("timestamp query {index} was already written")]
    AlreadyWritten { index: u32 },

    #[error("timestamp pool has no recorded queries to resolve")]
    NothingRecorded,

    #[error("timestamp query {index} was not written")]
    Unwritten { index: u32 },

    #[error("timestamp readback of {pairs} pairs from {first} exceeds pool count {count}")]
    RangeInvalid { first: u32, pairs: u32, count: u32 },

    #[error("timestamp output holds {len} values but {pairs} pairs were requested")]
    OutputTooSmall { pairs: u32, len: usize },
}

pub(crate) fn check_range(offset: u64, len: u64, size: u64) -> Result<(), ResourceError> {
    let fits = offset.checked_add(len).is_some_and(|end| end <= size);

    if fits {
        return Ok(());
    }

    Err(ResourceError::OutOfBounds { offset, len, size })
}

pub(crate) fn check_alignment(value: u64, alignment: u64) -> Result<(), ResourceError> {
    if value.is_multiple_of(alignment) {
        return Ok(());
    }

    Err(ResourceError::Misaligned { value, alignment })
}
