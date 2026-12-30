use neon_ui::Color as UiColor;

use super::{DEFAULT_WIDTH, Line, Scene};

pub struct LineBuilder<'a> {
    scene: &'a mut Scene,
    from: [f64; 3],
    to: [f64; 3],
    color: UiColor,
    width: f32,
}

impl<'a> LineBuilder<'a> {
    pub(super) fn new(scene: &'a mut Scene, from: [f64; 3], to: [f64; 3]) -> Self {
        Self {
            scene,
            from,
            to,
            color: UiColor::WHITE,
            width: DEFAULT_WIDTH,
        }
    }

    pub fn color(mut self, color: UiColor) -> Self {
        self.color = color;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn draw(self) {
        self.scene.lines.push(Line {
            ends: [self.from, self.to],
            color: self.color.into(),
            width: self.width,
        });
    }
}
