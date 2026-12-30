#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Upright,
    Flipped,
}

impl Orientation {
    pub const fn vertical(self) -> f32 {
        match self {
            Self::Upright => 1.0,
            Self::Flipped => -1.0,
        }
    }
}
