use neon_render::{
    Orientation, TextureFormat,
    external::{ExternalLayout, ExternalRenderTarget},
};

pub const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

#[derive(Clone, Copy)]
pub struct Surface {
    pub target: ExternalRenderTarget,
    pub extent: [u32; 2],
    pub format: TextureFormat,
    pub layout: ExternalLayout,
    pub orientation: Orientation,
}
