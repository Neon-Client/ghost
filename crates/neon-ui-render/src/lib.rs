mod atlas;
mod blur;
mod glyphs;
mod image;
mod pipeline;
mod primitive;

neon_render::include_shaders!();

pub use atlas::{ATLAS_SIZE, AtlasKey, GlyphAtlas, RasterJob, Slot, snap_position, snap_size};
pub use blur::{BlurConfig, BlurKind};
pub use glyphs::{
    Curve, FontIndex, FontMetrics, GlyphError, GlyphInfo, GlyphStore, append_bands, pack_half2,
};
pub use image::Image;
pub use pipeline::UiRenderer;
pub use primitive::{
    BLUR_BREAK_FLAG, BLUR_MASK, BLUR_SHIFT, DITHER_FLAG, DrawList, GLYPH_CACHED_FLAG, Gradient,
    Primitive, PrimitiveKind, pack_color,
};
