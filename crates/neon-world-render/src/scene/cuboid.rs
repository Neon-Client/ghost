use neon_ui::Color as UiColor;

use super::{DEFAULT_WIDTH, Scene};

const DEFAULT_FILL_ALPHA: u8 = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edges {
    pub bottom: bool,
    pub top: bool,
    pub sides: bool,
}

pub struct CuboidBuilder<'a> {
    scene: &'a mut Scene,
    min: [f64; 3],
    max: [f64; 3],
    color: UiColor,
    fill: Option<UiColor>,
    fill_alpha: u8,
    filled: bool,
    outline: Option<UiColor>,
    outline_width: f32,
    outlined: bool,
    edges: Edges,
}

impl Edges {
    pub const ALL: Self = Self {
        bottom: true,
        top: true,
        sides: true,
    };
}

impl Default for Edges {
    fn default() -> Self {
        Self::ALL
    }
}

impl<'a> CuboidBuilder<'a> {
    pub(super) fn new(scene: &'a mut Scene, min: [f64; 3], max: [f64; 3]) -> Self {
        Self {
            scene,
            min,
            max,
            color: UiColor::WHITE,
            fill: None,
            fill_alpha: DEFAULT_FILL_ALPHA,
            filled: true,
            outline: None,
            outline_width: DEFAULT_WIDTH,
            outlined: true,
            edges: Edges::ALL,
        }
    }

    pub fn color(mut self, color: UiColor) -> Self {
        self.color = color;
        self
    }

    pub fn fill(mut self, color: UiColor) -> Self {
        self.fill = Some(color);
        self
    }

    pub fn fill_alpha(mut self, alpha: u8) -> Self {
        self.fill_alpha = alpha;
        self
    }

    pub fn no_fill(mut self) -> Self {
        self.filled = false;
        self
    }

    pub fn outline(mut self, color: UiColor) -> Self {
        self.outline = Some(color);
        self
    }

    pub fn outline_width(mut self, width: f32) -> Self {
        self.outline_width = width;
        self
    }

    pub fn no_outline(mut self) -> Self {
        self.outlined = false;
        self
    }

    pub fn edges(mut self, edges: Edges) -> Self {
        self.edges = edges;
        self
    }

    pub fn draw(self) {
        let Self {
            scene,
            min,
            max,
            color,
            fill,
            fill_alpha,
            filled,
            outline,
            outline_width,
            outlined,
            edges,
        } = self;

        let corner = |index: usize| -> [f64; 3] {
            std::array::from_fn(|axis| {
                if index & (1 << axis) == 0 {
                    min[axis]
                } else {
                    max[axis]
                }
            })
        };

        if filled {
            let fill = fill.unwrap_or_else(|| {
                let [red, green, blue, _] = color.to_array();

                UiColor::rgba(red, green, blue, fill_alpha)
            });

            for axis in 0..3 {
                let first = (axis + 1) % 3;
                let second = (axis + 2) % 3;

                for face in 0..2 {
                    let base = face << axis;
                    let a = corner(base);
                    let b = corner(base | 1 << first);
                    let c = corner(base | 1 << first | 1 << second);
                    let d = corner(base | 1 << second);

                    scene.push_triangle([a, b, c], fill.into());
                    scene.push_triangle([a, c, d], fill.into());
                }
            }
        }

        if outlined {
            let outline = outline.unwrap_or(color);

            for index in 0..8 {
                for axis in 0..3 {
                    let wanted = match axis {
                        1 => edges.sides,
                        _ if index & 0b10 == 0 => edges.bottom,
                        _ => edges.top,
                    };

                    if wanted && index & (1 << axis) == 0 {
                        scene
                            .line(corner(index), corner(index | (1 << axis)))
                            .color(outline)
                            .width(outline_width)
                            .draw();
                    }
                }
            }
        }
    }
}
