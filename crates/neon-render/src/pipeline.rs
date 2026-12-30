use std::{collections::BTreeMap, sync::Arc};

use bitflags::bitflags;

use crate::{
    backend::Backend,
    error::{Error, Label, PipelineError},
    sampler::CompareFunction,
    shader::{
        PushConstantRange, ResourceAccess, ResourceKind, ShaderModule, ShaderStage,
        merge_push_constant_ranges,
    },
    texture::TextureFormat,
};

pub const MAX_COLOR_TARGETS: usize = 8;

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum PrimitiveTopology {
    PointList,
    LineList,
    LineStrip,
    #[default]
    TriangleList,
    TriangleStrip,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum CullMode {
    None,
    Front,
    #[default]
    Back,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum FrontFace {
    #[default]
    Ccw,
    Cw,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum PolygonMode {
    #[default]
    Fill,
    Line,
    Point,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct PrimitiveState {
    pub topology: PrimitiveTopology,
    pub cull_mode: CullMode,
    pub front_face: FrontFace,
    pub polygon_mode: PolygonMode,
    pub unclipped_depth: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DepthBias {
    pub constant_factor: f32,
    pub slope_factor: f32,
    pub clamp: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthState {
    pub write_enabled: bool,
    pub compare: CompareFunction,
    pub bias: DepthBias,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum BlendFactor {
    Zero,
    One,
    SrcColor,
    OneMinusSrcColor,
    SrcAlpha,
    OneMinusSrcAlpha,
    DstColor,
    OneMinusDstColor,
    DstAlpha,
    OneMinusDstAlpha,
    SrcAlphaSaturated,
    Constant,
    OneMinusConstant,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum BlendOperation {
    Add,
    Subtract,
    ReverseSubtract,
    Min,
    Max,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct BlendComponent {
    pub src_factor: BlendFactor,
    pub dst_factor: BlendFactor,
    pub operation: BlendOperation,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct BlendState {
    pub color: BlendComponent,
    pub alpha: BlendComponent,
}

bitflags! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct ColorWrites: u8 {
        const RED = 1 << 0;
        const GREEN = 1 << 1;
        const BLUE = 1 << 2;
        const ALPHA = 1 << 3;
        const COLOR = Self::RED.bits() | Self::GREEN.bits() | Self::BLUE.bits();
        const ALL = Self::COLOR.bits() | Self::ALPHA.bits();
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct ColorTargetState {
    pub format: TextureFormat,
    pub blend: BlendState,
    pub writes: ColorWrites,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum VertexFormat {
    Float32,
    Float32x2,
    Float32x3,
    Float32x4,
    Uint8x4,
    Unorm8x4,
    Snorm8x4,
    Uint16x2,
    Uint16x4,
    Float16x2,
    Float16x4,
    Sint32,
    Sint32x2,
    Sint32x3,
    Sint32x4,
    Uint32,
    Uint32x2,
    Uint32x3,
    Uint32x4,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum VertexStepMode {
    #[default]
    Vertex,
    Instance,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct VertexAttribute {
    pub format: VertexFormat,
    pub offset: u64,
    pub shader_location: u32,
}

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct VertexBufferLayout {
    pub array_stride: u64,
    pub step_mode: VertexStepMode,
    pub attributes: Vec<VertexAttribute>,
}

pub struct RenderPipelineDescriptor<'a, B: Backend> {
    pub label: Option<&'a str>,
    pub vertex: &'a ShaderModule<B>,
    pub fragment: Option<&'a ShaderModule<B>>,
    pub primitive: PrimitiveState,
    pub depth: Option<DepthState>,
    pub depth_format: Option<TextureFormat>,
    pub color_targets: &'a [ColorTargetState],
    pub vertex_buffers: &'a [VertexBufferLayout],
}

pub struct ComputePipelineDescriptor<'a, B: Backend> {
    pub label: Option<&'a str>,
    pub module: &'a ShaderModule<B>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct PipelineBinding {
    pub name: String,
    pub kind: ResourceKind,
    pub binding: u32,
    pub count: u32,
    pub access: ResourceAccess,
    pub stages: ShaderStage,
}

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct BindingLayout {
    pub bindings: Vec<PipelineBinding>,
    pub push_constant_ranges: Vec<PushConstantRange>,
}

#[derive(Debug)]
pub struct RenderPipeline<B: Backend> {
    raw: B::RenderPipeline,
    label: Label,
    layout: Arc<BindingLayout>,
    color_formats: Vec<TextureFormat>,
    depth_format: Option<TextureFormat>,
}

#[derive(Debug)]
pub struct ComputePipeline<B: Backend> {
    raw: B::ComputePipeline,
    label: Label,
    layout: Arc<BindingLayout>,
}

impl Default for DepthState {
    fn default() -> Self {
        Self {
            write_enabled: true,
            compare: CompareFunction::Less,
            bias: DepthBias::default(),
        }
    }
}

impl BlendComponent {
    pub const REPLACE: Self = Self::new(BlendFactor::One, BlendFactor::Zero);
    pub const OVER: Self = Self::new(BlendFactor::SrcAlpha, BlendFactor::OneMinusSrcAlpha);
    pub const ADD: Self = Self::new(BlendFactor::One, BlendFactor::One);
    pub const PREMULTIPLIED_OVER: Self = Self::new(BlendFactor::One, BlendFactor::OneMinusSrcAlpha);

    pub const fn new(src_factor: BlendFactor, dst_factor: BlendFactor) -> Self {
        Self {
            src_factor,
            dst_factor,
            operation: BlendOperation::Add,
        }
    }
}

impl Default for BlendComponent {
    fn default() -> Self {
        Self::REPLACE
    }
}

impl BlendState {
    pub const REPLACE: Self = Self::uniform(BlendComponent::REPLACE);
    pub const ALPHA_BLENDING: Self = Self::uniform(BlendComponent::OVER);
    pub const ADDITIVE: Self = Self::uniform(BlendComponent::ADD);
    pub const PREMULTIPLIED_ALPHA: Self = Self::uniform(BlendComponent::PREMULTIPLIED_OVER);

    const fn uniform(component: BlendComponent) -> Self {
        Self {
            color: component,
            alpha: component,
        }
    }
}

impl Default for ColorWrites {
    fn default() -> Self {
        Self::ALL
    }
}

impl ColorTargetState {
    pub const fn new(format: TextureFormat) -> Self {
        Self::blended(format, BlendState::REPLACE)
    }

    pub const fn blended(format: TextureFormat, blend: BlendState) -> Self {
        Self {
            format,
            blend,
            writes: ColorWrites::ALL,
        }
    }
}

impl VertexFormat {
    pub const fn byte_size(self) -> u64 {
        match self {
            Self::Float32
            | Self::Sint32
            | Self::Uint32
            | Self::Uint8x4
            | Self::Unorm8x4
            | Self::Snorm8x4
            | Self::Uint16x2
            | Self::Float16x2 => 4,
            Self::Float32x2
            | Self::Sint32x2
            | Self::Uint32x2
            | Self::Uint16x4
            | Self::Float16x4 => 8,
            Self::Float32x3 | Self::Sint32x3 | Self::Uint32x3 => 12,
            Self::Float32x4 | Self::Sint32x4 | Self::Uint32x4 => 16,
        }
    }

    pub const fn component_count(self) -> u32 {
        match self {
            Self::Float32 | Self::Sint32 | Self::Uint32 => 1,
            Self::Float32x2
            | Self::Sint32x2
            | Self::Uint32x2
            | Self::Uint16x2
            | Self::Float16x2 => 2,
            Self::Float32x3 | Self::Sint32x3 | Self::Uint32x3 => 3,
            Self::Float32x4
            | Self::Sint32x4
            | Self::Uint32x4
            | Self::Uint8x4
            | Self::Unorm8x4
            | Self::Snorm8x4
            | Self::Uint16x4
            | Self::Float16x4 => 4,
        }
    }
}

impl<'a, B: Backend> RenderPipelineDescriptor<'a, B> {
    pub fn new(vertex: &'a ShaderModule<B>, fragment: Option<&'a ShaderModule<B>>) -> Self {
        Self {
            label: None,
            vertex,
            fragment,
            primitive: PrimitiveState::default(),
            depth: None,
            depth_format: None,
            color_targets: &[],
            vertex_buffers: &[],
        }
    }
}

impl BindingLayout {
    pub fn binding(&self, name: &str) -> Option<&PipelineBinding> {
        self.bindings.iter().find(|binding| binding.name == name)
    }

    pub fn push_constant_size(&self) -> u32 {
        crate::shader::push_constant_size(&self.push_constant_ranges)
    }

    pub(crate) fn from_modules<B: Backend>(modules: &[&ShaderModule<B>]) -> Result<Self, Error<B>> {
        let mut by_name: BTreeMap<&str, PipelineBinding> = BTreeMap::new();
        let mut names_by_slot: BTreeMap<u32, &str> = BTreeMap::new();

        for module in modules {
            for resource in module.reflection().resources.iter() {
                let name = resource.name.as_ref();

                let claimed = *names_by_slot.entry(resource.binding).or_insert(name);

                if claimed != name {
                    return Err(PipelineError::BindingSlotConflict {
                        binding: resource.binding,
                        first: claimed.to_owned(),
                        second: name.to_owned(),
                    }
                    .into());
                }

                let entry = by_name.entry(name).or_insert_with(|| PipelineBinding {
                    name: name.to_owned(),
                    kind: resource.kind,
                    binding: resource.binding,
                    count: resource.count,
                    access: resource.access,
                    stages: ShaderStage::empty(),
                });

                let consistent = entry.kind == resource.kind
                    && entry.binding == resource.binding
                    && entry.count == resource.count
                    && entry.access == resource.access;

                if !consistent {
                    return Err(PipelineError::BindingConflict {
                        name: name.to_owned(),
                    }
                    .into());
                }

                entry.stages |= module.stage();
            }
        }

        let mut bindings: Vec<PipelineBinding> = by_name.into_values().collect();

        bindings.sort_by_key(|binding| binding.binding);

        let push_constant_ranges =
            merge_push_constant_ranges(modules.iter().map(|module| module.reflection()));

        Ok(Self {
            bindings,
            push_constant_ranges,
        })
    }
}

impl<B: Backend> RenderPipeline<B> {
    pub(crate) fn new(
        raw: B::RenderPipeline,
        descriptor: &RenderPipelineDescriptor<'_, B>,
        layout: BindingLayout,
    ) -> Self {
        Self {
            raw,
            label: descriptor.label.map(str::to_owned),
            layout: Arc::new(layout),
            color_formats: descriptor
                .color_targets
                .iter()
                .map(|target| target.format)
                .collect(),
            depth_format: descriptor.depth_format,
        }
    }

    pub fn raw(&self) -> &B::RenderPipeline {
        &self.raw
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn layout(&self) -> &BindingLayout {
        &self.layout
    }

    pub(crate) fn shared_layout(&self) -> &Arc<BindingLayout> {
        &self.layout
    }

    pub fn color_formats(&self) -> &[TextureFormat] {
        &self.color_formats
    }

    pub fn depth_format(&self) -> Option<TextureFormat> {
        self.depth_format
    }
}

impl<B: Backend> ComputePipeline<B> {
    pub(crate) fn new(
        raw: B::ComputePipeline,
        descriptor: &ComputePipelineDescriptor<'_, B>,
        layout: BindingLayout,
    ) -> Self {
        Self {
            raw,
            label: descriptor.label.map(str::to_owned),
            layout: Arc::new(layout),
        }
    }

    pub fn raw(&self) -> &B::ComputePipeline {
        &self.raw
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn layout(&self) -> &BindingLayout {
        &self.layout
    }

    pub(crate) fn shared_layout(&self) -> &Arc<BindingLayout> {
        &self.layout
    }
}
