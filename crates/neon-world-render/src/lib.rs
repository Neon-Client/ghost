mod highlight;
mod renderer;
mod scene;

neon_render::include_shaders!();

pub use highlight::{HighlightConfig, HighlightRenderer};
pub use renderer::WorldRenderer;
pub use scene::{Color, CuboidBuilder, Edges, Line, LineBuilder, Scene, Triangle, View};
