pub use cuboid::{CuboidBuilder, Edges};
pub use line::LineBuilder;
use neon_ui::Color as UiColor;

mod cuboid;
mod line;

const DEFAULT_WIDTH: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub [f32; 4]);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub origin: [f64; 3],
    pub view_projection: [f32; 16],
}

#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub ends: [[f64; 3]; 2],
    pub color: Color,
    pub width: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Triangle {
    pub corners: [[f64; 3]; 3],
    pub color: Color,
}

#[derive(Debug, Default)]
pub struct Scene {
    pub lines: Vec<Line>,
    pub triangles: Vec<Triangle>,
}

impl From<UiColor> for Color {
    fn from(color: UiColor) -> Self {
        let [red, green, blue, alpha] = color.to_array().map(|channel| f32::from(channel) / 255.0);

        Self([red * alpha, green * alpha, blue * alpha, alpha])
    }
}

impl Scene {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.triangles.is_empty()
    }

    pub fn line(&mut self, from: [f64; 3], to: [f64; 3]) -> LineBuilder<'_> {
        LineBuilder::new(self, from, to)
    }

    pub fn cuboid(&mut self, min: [f64; 3], max: [f64; 3]) -> CuboidBuilder<'_> {
        CuboidBuilder::new(self, min, max)
    }

    fn push_triangle(&mut self, corners: [[f64; 3]; 3], color: Color) {
        self.triangles.push(Triangle { corners, color });
    }
}
