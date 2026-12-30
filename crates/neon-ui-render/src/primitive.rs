use bytemuck::{Pod, Zeroable};

use crate::image::Image;

pub const DITHER_FLAG: u32 = 1 << 4;
pub const GLYPH_CACHED_FLAG: u32 = 1 << 5;
pub const BLUR_BREAK_FLAG: u32 = 1 << 6;
pub const BLUR_SHIFT: u32 = 8;
pub const BLUR_MASK: u32 = 0xff << BLUR_SHIFT;

const KIND_MASK: u32 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum PrimitiveKind {
    Rectangle = 0,
    Circle = 1,
    Triangle = 2,
    Glyph = 3,
    Fillet = 4,
    Merged = 5,
    Image = 6,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Gradient {
    Linear = 0,
    Flowing = 1,
    Classic = 2,
    Hue = 3,
    Span = 4,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Primitive {
    pub rect: [f32; 4],
    pub clip: [f32; 4],
    pub radii: [f32; 4],
    pub fill: u32,
    pub fill_end: u32,
    pub outline: u32,
    pub outline_width: f32,
    pub shadow_color: u32,
    pub shadow_radius: f32,
    pub kind: u32,
    pub rotation: f32,
    pub soft_mask: [f32; 4],
    pub extra: [f32; 4],
    pub shadow_end: u32,
    pub gradient: u32,
    pub span: [f32; 2],
}

impl Primitive {
    pub const UNCLIPPED: [f32; 4] = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
    pub const UNMASKED: [f32; 4] = [-1.0e6, -1.0e6 + 1.0, 1.0e6, 1.0e6 + 1.0];

    pub fn new(kind: PrimitiveKind, rect: [f32; 4], fill: u32) -> Self {
        Self {
            rect,
            clip: Self::UNCLIPPED,
            radii: [0.0; 4],
            fill,
            fill_end: fill,
            outline: 0,
            outline_width: 0.0,
            shadow_color: 0,
            shadow_radius: 0.0,
            kind: kind as u32,
            rotation: 0.0,
            soft_mask: Self::UNMASKED,
            extra: [0.0; 4],
            shadow_end: 0,
            gradient: Gradient::Linear as u32,
            span: [0.0; 2],
        }
    }
}

impl Primitive {
    pub fn glyph(rect: [f32; 4], color: u32, band_offset: u32) -> Self {
        Self {
            outline: band_offset,
            ..Self::new(PrimitiveKind::Glyph, rect, color)
        }
    }

    pub fn image(rect: [f32; 4], tint: u32, index: u32) -> Self {
        Self {
            outline: index,
            ..Self::new(PrimitiveKind::Image, rect, tint)
        }
    }

    pub fn cached_glyph(&self, rect: [f32; 4], region: [f32; 4], uv: [f32; 4]) -> Self {
        Self {
            rect,
            radii: region,
            extra: uv,
            kind: self.kind | GLYPH_CACHED_FLAG,
            ..*self
        }
    }

    pub fn is_merged(&self) -> bool {
        self.kind & KIND_MASK == PrimitiveKind::Merged as u32
    }

    pub fn is_glyph(&self) -> bool {
        self.kind & KIND_MASK == PrimitiveKind::Glyph as u32
    }

    pub fn is_image(&self) -> bool {
        self.kind & KIND_MASK == PrimitiveKind::Image as u32
    }

    pub fn image_index(&self) -> usize {
        self.outline as usize
    }

    pub fn has_blur(&self) -> bool {
        self.kind & BLUR_MASK != 0
    }

    pub fn has_blur_break(&self) -> bool {
        self.kind & BLUR_BREAK_FLAG != 0
    }

    pub fn band_offset(&self) -> u32 {
        self.outline
    }
}

impl Default for Primitive {
    fn default() -> Self {
        Self::new(PrimitiveKind::Rectangle, [0.0; 4], 0)
    }
}

#[derive(Clone, Debug, Default)]
pub struct DrawList {
    pub primitives: Vec<Primitive>,
    pub shapes: Vec<[f32; 4]>,
    pub images: Vec<Image>,
    pub time: f32,
}

impl DrawList {
    pub fn clear(&mut self) {
        self.primitives.clear();
        self.shapes.clear();
        self.images.clear();
    }

    pub fn push(&mut self, primitive: Primitive) {
        self.primitives.push(primitive);
    }
}

pub fn pack_color(rgba: [u8; 4]) -> u32 {
    u32::from_le_bytes(rgba)
}
