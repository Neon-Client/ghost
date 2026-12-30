use neon_render::{
    pipeline::{BlendFactor, BlendOperation, PrimitiveTopology, VertexFormat},
    sampler::{AddressMode, FilterMode},
    texture::TextureFormat,
};

use crate::error::OpenGlError;

#[derive(Clone, Copy)]
pub(crate) struct PixelFormat {
    pub internal: u32,
    pub external: u32,
    pub bytes: u32,
    pub kind: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct Attribute {
    pub components: i32,
    pub kind: u32,
    pub normalized: bool,
    pub integer: bool,
}

pub(crate) fn pixel_format(format: TextureFormat) -> Result<PixelFormat, OpenGlError> {
    let (internal, external, bytes, kind) = match format {
        TextureFormat::R8Unorm => (glow::R8, glow::RED, 1, glow::UNSIGNED_BYTE),
        TextureFormat::Rg16Unorm => (glow::RG16, glow::RG, 4, glow::UNSIGNED_SHORT),
        TextureFormat::Rg16Float => (glow::RG16F, glow::RG, 4, glow::HALF_FLOAT),
        TextureFormat::Rgba8Unorm => (glow::RGBA8, glow::RGBA, 4, glow::UNSIGNED_BYTE),
        TextureFormat::Rgba8UnormSrgb => (glow::SRGB8_ALPHA8, glow::RGBA, 4, glow::UNSIGNED_BYTE),
        TextureFormat::Bgra8Unorm => (glow::RGBA8, glow::BGRA, 4, glow::UNSIGNED_BYTE),
        TextureFormat::Rgba16Float => (glow::RGBA16F, glow::RGBA, 8, glow::HALF_FLOAT),
        TextureFormat::Rgba32Uint => (glow::RGBA32UI, glow::RGBA_INTEGER, 16, glow::UNSIGNED_INT),

        _ => {
            return Err(OpenGlError::Unsupported {
                operation: "this texture format",
            });
        }
    };

    Ok(PixelFormat {
        internal,
        external,
        bytes,
        kind,
    })
}

pub(crate) fn attribute(format: VertexFormat) -> Attribute {
    let (components, kind, normalized, integer) = match format {
        VertexFormat::Float32 => (1, glow::FLOAT, false, false),
        VertexFormat::Float32x2 => (2, glow::FLOAT, false, false),
        VertexFormat::Float32x3 => (3, glow::FLOAT, false, false),
        VertexFormat::Float32x4 => (4, glow::FLOAT, false, false),
        VertexFormat::Uint8x4 => (4, glow::UNSIGNED_BYTE, false, true),
        VertexFormat::Unorm8x4 => (4, glow::UNSIGNED_BYTE, true, false),
        VertexFormat::Snorm8x4 => (4, glow::BYTE, true, false),
        VertexFormat::Uint16x2 => (2, glow::UNSIGNED_SHORT, false, true),
        VertexFormat::Uint16x4 => (4, glow::UNSIGNED_SHORT, false, true),
        VertexFormat::Float16x2 => (2, glow::HALF_FLOAT, false, false),
        VertexFormat::Float16x4 => (4, glow::HALF_FLOAT, false, false),
        VertexFormat::Sint32 => (1, glow::INT, false, true),
        VertexFormat::Sint32x2 => (2, glow::INT, false, true),
        VertexFormat::Sint32x3 => (3, glow::INT, false, true),
        VertexFormat::Sint32x4 => (4, glow::INT, false, true),
        VertexFormat::Uint32 => (1, glow::UNSIGNED_INT, false, true),
        VertexFormat::Uint32x2 => (2, glow::UNSIGNED_INT, false, true),
        VertexFormat::Uint32x3 => (3, glow::UNSIGNED_INT, false, true),
        VertexFormat::Uint32x4 => (4, glow::UNSIGNED_INT, false, true),
    };

    Attribute {
        components,
        kind,
        normalized,
        integer,
    }
}

pub(crate) fn topology(topology: PrimitiveTopology) -> u32 {
    match topology {
        PrimitiveTopology::PointList => glow::POINTS,
        PrimitiveTopology::LineList => glow::LINES,
        PrimitiveTopology::LineStrip => glow::LINE_STRIP,
        PrimitiveTopology::TriangleList => glow::TRIANGLES,
        PrimitiveTopology::TriangleStrip => glow::TRIANGLE_STRIP,
    }
}

pub(crate) fn blend_factor(factor: BlendFactor) -> u32 {
    match factor {
        BlendFactor::Zero => glow::ZERO,
        BlendFactor::One => glow::ONE,
        BlendFactor::SrcColor => glow::SRC_COLOR,
        BlendFactor::OneMinusSrcColor => glow::ONE_MINUS_SRC_COLOR,
        BlendFactor::SrcAlpha => glow::SRC_ALPHA,
        BlendFactor::OneMinusSrcAlpha => glow::ONE_MINUS_SRC_ALPHA,
        BlendFactor::DstColor => glow::DST_COLOR,
        BlendFactor::OneMinusDstColor => glow::ONE_MINUS_DST_COLOR,
        BlendFactor::DstAlpha => glow::DST_ALPHA,
        BlendFactor::OneMinusDstAlpha => glow::ONE_MINUS_DST_ALPHA,
        BlendFactor::SrcAlphaSaturated => glow::SRC_ALPHA_SATURATE,
        BlendFactor::Constant => glow::CONSTANT_COLOR,
        BlendFactor::OneMinusConstant => glow::ONE_MINUS_CONSTANT_COLOR,
    }
}

pub(crate) fn blend_operation(operation: BlendOperation) -> u32 {
    match operation {
        BlendOperation::Add => glow::FUNC_ADD,
        BlendOperation::Subtract => glow::FUNC_SUBTRACT,
        BlendOperation::ReverseSubtract => glow::FUNC_REVERSE_SUBTRACT,
        BlendOperation::Min => glow::MIN,
        BlendOperation::Max => glow::MAX,
    }
}

pub(crate) fn address_mode(mode: AddressMode) -> i32 {
    (match mode {
        AddressMode::Repeat => glow::REPEAT,
        AddressMode::MirroredRepeat => glow::MIRRORED_REPEAT,
        AddressMode::ClampToEdge => glow::CLAMP_TO_EDGE,
        AddressMode::ClampToBorder => glow::CLAMP_TO_BORDER,
    }) as i32
}

pub(crate) fn filter(mode: FilterMode) -> i32 {
    (match mode {
        FilterMode::Nearest => glow::NEAREST,
        FilterMode::Linear => glow::LINEAR,
    }) as i32
}
