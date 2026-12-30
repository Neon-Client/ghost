use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

use bitflags::bitflags;
use thiserror::Error as ThisError;

use crate::{
    backend::Backend,
    error::Label,
    pipeline::{VertexAttribute, VertexBufferLayout, VertexFormat, VertexStepMode},
};

pub const SPIRV_MAGIC: u32 = 0x0723_0203;
pub const HLSL_PUSH_CONSTANT_REGISTER: u32 = 13;
pub const HLSL_CBUFFER_REGISTERS: u32 = HLSL_PUSH_CONSTANT_REGISTER;
pub const HLSL_SRV_REGISTERS: u32 = 128;
pub const HLSL_SAMPLER_REGISTERS: u32 = 16;
pub const HLSL_UAV_REGISTERS: u32 = 8;

bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub struct ShaderStage: u32 {
        const VERTEX = 1 << 0;
        const FRAGMENT = 1 << 1;
        const COMPUTE = 1 << 2;
        const VERTEX_FRAGMENT = Self::VERTEX.bits() | Self::FRAGMENT.bits();
        const ALL = Self::VERTEX_FRAGMENT.bits() | Self::COMPUTE.bits();
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ScalarKind {
    Float,
    Sint,
    Uint,
    Bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct VertexInput<'a> {
    pub name: Cow<'a, str>,
    pub location: u32,
    pub scalar: ScalarKind,
    pub bit_width: u32,
    pub vector_size: u32,
    pub columns: u32,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ResourceKind {
    UniformBuffer,
    StorageBuffer,
    SampledTexture,
    StorageTexture,
    Sampler,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ResourceAccess {
    ReadOnly,
    WriteOnly,
    ReadWrite,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct ShaderResource<'a> {
    pub name: Cow<'a, str>,
    pub kind: ResourceKind,
    pub binding: u32,
    pub count: u32,
    pub access: ResourceAccess,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct PushConstantBlock<'a> {
    pub name: Cow<'a, str>,
    pub offset: u32,
    pub size: u32,
    pub stage: ShaderStage,
}

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Reflection<'a> {
    pub vertex_inputs: Cow<'a, [VertexInput<'a>]>,
    pub resources: Cow<'a, [ShaderResource<'a>]>,
    pub push_constants: Cow<'a, [PushConstantBlock<'a>]>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct PushConstantRange {
    pub stages: ShaderStage,
    pub offset: u32,
    pub size: u32,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum UnsupportedVertexInput {
    Matrix {
        columns: u32,
    },
    HalfVectorWidth {
        vector_size: u32,
    },
    BitWidth {
        scalar: ScalarKind,
        bit_width: u32,
    },
    VectorWidth {
        scalar: ScalarKind,
        vector_size: u32,
    },
    Scalar {
        scalar: ScalarKind,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, ThisError)]
pub enum ReflectionError {
    #[error("duplicate reflected vertex input location {location}")]
    DuplicateVertexLocation { location: u32 },

    #[error(
        "cannot infer vertex input {name:?} at location {location}: {reason:?}; specify vertex buffers explicitly"
    )]
    UnsupportedVertexInput {
        name: String,
        location: u32,
        reason: UnsupportedVertexInput,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct ShaderModuleDescriptor<'a> {
    pub label: Option<&'a str>,
    pub stage: ShaderStage,
    pub entry_point: &'a str,
    pub spirv: &'a [u32],
    pub hlsl: &'a str,
    pub glsl: &'a str,
    pub reflection: &'a Reflection<'a>,
}

#[derive(Debug)]
pub struct ShaderModule<B: Backend> {
    raw: B::ShaderModule,
    label: Label,
    stage: ShaderStage,
    entry_point: String,
    reflection: Reflection<'static>,
}

impl ShaderStage {
    pub const fn is_single(self) -> bool {
        self.bits().count_ones() == 1
    }
}

impl VertexInput<'_> {
    pub fn to_static(&self) -> VertexInput<'static> {
        VertexInput {
            name: owned(&self.name),
            ..*self
        }
    }
}

impl ShaderResource<'_> {
    pub fn to_static(&self) -> ShaderResource<'static> {
        ShaderResource {
            name: owned(&self.name),
            ..*self
        }
    }
}

impl PushConstantBlock<'_> {
    pub fn to_static(&self) -> PushConstantBlock<'static> {
        PushConstantBlock {
            name: owned(&self.name),
            ..*self
        }
    }
}

impl Reflection<'_> {
    pub fn to_static(&self) -> Reflection<'static> {
        Reflection {
            vertex_inputs: self
                .vertex_inputs
                .iter()
                .map(VertexInput::to_static)
                .collect(),
            resources: self
                .resources
                .iter()
                .map(ShaderResource::to_static)
                .collect(),
            push_constants: self
                .push_constants
                .iter()
                .map(PushConstantBlock::to_static)
                .collect(),
        }
    }
}

impl PushConstantRange {
    pub const fn end(&self) -> u32 {
        self.offset + self.size
    }
}

impl<B: Backend> ShaderModule<B> {
    pub(crate) fn new(raw: B::ShaderModule, descriptor: &ShaderModuleDescriptor<'_>) -> Self {
        Self {
            raw,
            label: descriptor.label.map(str::to_owned),
            stage: descriptor.stage,
            entry_point: descriptor.entry_point.to_owned(),
            reflection: descriptor.reflection.to_static(),
        }
    }

    pub fn raw(&self) -> &B::ShaderModule {
        &self.raw
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn stage(&self) -> ShaderStage {
        self.stage
    }

    pub fn entry_point(&self) -> &str {
        &self.entry_point
    }

    pub fn reflection(&self) -> &Reflection<'static> {
        &self.reflection
    }
}

fn owned(name: &str) -> Cow<'static, str> {
    Cow::Owned(name.to_owned())
}

pub fn infer_vertex_layout(
    reflection: &Reflection<'_>,
) -> Result<Vec<VertexBufferLayout>, ReflectionError> {
    if reflection.vertex_inputs.is_empty() {
        return Ok(Vec::new());
    }

    let mut inputs: Vec<&VertexInput<'_>> = reflection.vertex_inputs.iter().collect();

    inputs.sort_by_key(|input| input.location);

    let mut used_locations = BTreeSet::new();
    let mut attributes = Vec::with_capacity(inputs.len());
    let mut offset = 0;

    for input in inputs {
        if !used_locations.insert(input.location) {
            return Err(ReflectionError::DuplicateVertexLocation {
                location: input.location,
            });
        }

        let format = vertex_format(input)?;

        attributes.push(VertexAttribute {
            format,
            offset,
            shader_location: input.location,
        });

        offset += format.byte_size();
    }

    Ok(vec![VertexBufferLayout {
        array_stride: offset,
        step_mode: VertexStepMode::Vertex,
        attributes,
    }])
}

fn vertex_format(input: &VertexInput<'_>) -> Result<VertexFormat, ReflectionError> {
    let unsupported = |reason| ReflectionError::UnsupportedVertexInput {
        name: input.name.as_ref().to_owned(),
        location: input.location,
        reason,
    };

    if input.columns != 1 {
        return Err(unsupported(UnsupportedVertexInput::Matrix {
            columns: input.columns,
        }));
    }

    if input.scalar == ScalarKind::Float && input.bit_width == 16 {
        return match input.vector_size {
            2 => Ok(VertexFormat::Float16x2),
            4 => Ok(VertexFormat::Float16x4),
            vector_size => Err(unsupported(UnsupportedVertexInput::HalfVectorWidth {
                vector_size,
            })),
        };
    }

    if input.bit_width != 32 {
        return Err(unsupported(UnsupportedVertexInput::BitWidth {
            scalar: input.scalar,
            bit_width: input.bit_width,
        }));
    }

    let formats = match input.scalar {
        ScalarKind::Float => [
            VertexFormat::Float32,
            VertexFormat::Float32x2,
            VertexFormat::Float32x3,
            VertexFormat::Float32x4,
        ],
        ScalarKind::Sint => [
            VertexFormat::Sint32,
            VertexFormat::Sint32x2,
            VertexFormat::Sint32x3,
            VertexFormat::Sint32x4,
        ],
        ScalarKind::Uint => [
            VertexFormat::Uint32,
            VertexFormat::Uint32x2,
            VertexFormat::Uint32x3,
            VertexFormat::Uint32x4,
        ],

        ScalarKind::Bool => {
            return Err(unsupported(UnsupportedVertexInput::Scalar {
                scalar: input.scalar,
            }));
        }
    };

    let index = usize::try_from(input.vector_size.wrapping_sub(1)).unwrap_or(usize::MAX);

    formats.get(index).copied().ok_or_else(|| {
        unsupported(UnsupportedVertexInput::VectorWidth {
            scalar: input.scalar,
            vector_size: input.vector_size,
        })
    })
}

pub fn merge_push_constant_ranges<'r, 'a: 'r>(
    reflections: impl IntoIterator<Item = &'r Reflection<'a>>,
) -> Vec<PushConstantRange> {
    let mut stages_by_range: BTreeMap<(u32, u32), ShaderStage> = BTreeMap::new();

    for block in reflections
        .into_iter()
        .flat_map(|reflection| reflection.push_constants.iter())
        .filter(|block| block.size > 0)
    {
        let stages = if block.stage.is_empty() {
            ShaderStage::ALL
        } else {
            block.stage
        };

        *stages_by_range
            .entry((block.offset, block.size))
            .or_default() |= stages;
    }

    stages_by_range
        .into_iter()
        .map(|((offset, size), stages)| PushConstantRange {
            stages,
            offset,
            size,
        })
        .collect()
}

pub fn push_constant_size(ranges: &[PushConstantRange]) -> u32 {
    ranges.iter().map(PushConstantRange::end).max().unwrap_or(0)
}
