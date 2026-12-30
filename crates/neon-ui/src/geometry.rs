use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pos2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub min: Pos2,
    pub max: Pos2,
}

pub const fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}

pub const fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2 { x, y }
}

pub fn lerp(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}

impl Vec2 {
    pub const ZERO: Self = vec2(0.0, 0.0);
}

impl Pos2 {
    pub const ZERO: Self = pos2(0.0, 0.0);
}

impl Rect {
    pub const fn from_min_max(min: Pos2, max: Pos2) -> Self {
        Self { min, max }
    }

    pub fn from_min_size(min: Pos2, size: Vec2) -> Self {
        Self {
            min,
            max: min + size,
        }
    }

    pub fn from_center_size(center: Pos2, size: Vec2) -> Self {
        Self::from_min_size(center - size * 0.5, size)
    }

    pub fn from_point(point: Pos2) -> Self {
        Self::from_min_max(point, point)
    }

    pub fn width(&self) -> f32 {
        self.max.x - self.min.x
    }

    pub fn height(&self) -> f32 {
        self.max.y - self.min.y
    }

    pub fn size(&self) -> Vec2 {
        vec2(self.width(), self.height())
    }

    pub fn left(&self) -> f32 {
        self.min.x
    }

    pub fn right(&self) -> f32 {
        self.max.x
    }

    pub fn top(&self) -> f32 {
        self.min.y
    }

    pub fn bottom(&self) -> f32 {
        self.max.y
    }

    pub fn center(&self) -> Pos2 {
        pos2(
            (self.min.x + self.max.x) * 0.5,
            (self.min.y + self.max.y) * 0.5,
        )
    }

    pub fn left_top(&self) -> Pos2 {
        self.min
    }

    pub fn right_top(&self) -> Pos2 {
        pos2(self.max.x, self.min.y)
    }

    pub fn left_bottom(&self) -> Pos2 {
        pos2(self.min.x, self.max.y)
    }

    pub fn right_bottom(&self) -> Pos2 {
        self.max
    }

    pub fn left_center(&self) -> Pos2 {
        pos2(self.min.x, self.center().y)
    }

    pub fn right_center(&self) -> Pos2 {
        pos2(self.max.x, self.center().y)
    }

    pub fn contains(&self, point: Pos2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }

    pub fn is_positive(&self) -> bool {
        self.width() > 0.0 && self.height() > 0.0
    }

    pub fn intersects(&self, other: Rect) -> bool {
        self.min.x < other.max.x
            && other.min.x < self.max.x
            && self.min.y < other.max.y
            && other.min.y < self.max.y
    }

    pub fn intersect(&self, other: Rect) -> Rect {
        Rect::from_min_max(
            pos2(self.min.x.max(other.min.x), self.min.y.max(other.min.y)),
            pos2(self.max.x.min(other.max.x), self.max.y.min(other.max.y)),
        )
    }

    pub fn union(&self, other: Rect) -> Rect {
        Rect::from_min_max(
            pos2(self.min.x.min(other.min.x), self.min.y.min(other.min.y)),
            pos2(self.max.x.max(other.max.x), self.max.y.max(other.max.y)),
        )
    }

    pub fn expand(&self, amount: f32) -> Rect {
        Rect::from_min_max(
            pos2(self.min.x - amount, self.min.y - amount),
            pos2(self.max.x + amount, self.max.y + amount),
        )
    }

    pub fn shrink(&self, amount: f32) -> Rect {
        self.expand(-amount)
    }

    pub fn translate(&self, offset: Vec2) -> Rect {
        Rect::from_min_max(self.min + offset, self.max + offset)
    }

    pub fn as_array(&self) -> [f32; 4] {
        [self.min.x, self.min.y, self.max.x, self.max.y]
    }
}

impl Add<Vec2> for Pos2 {
    type Output = Pos2;

    fn add(self, other: Vec2) -> Pos2 {
        pos2(self.x + other.x, self.y + other.y)
    }
}

impl Sub<Vec2> for Pos2 {
    type Output = Pos2;

    fn sub(self, other: Vec2) -> Pos2 {
        pos2(self.x - other.x, self.y - other.y)
    }
}

impl Sub<Pos2> for Pos2 {
    type Output = Vec2;

    fn sub(self, other: Pos2) -> Vec2 {
        vec2(self.x - other.x, self.y - other.y)
    }
}

impl AddAssign<Vec2> for Pos2 {
    fn add_assign(&mut self, other: Vec2) {
        *self = *self + other;
    }
}

impl SubAssign<Vec2> for Pos2 {
    fn sub_assign(&mut self, other: Vec2) {
        *self = *self - other;
    }
}

impl Add for Vec2 {
    type Output = Vec2;

    fn add(self, other: Vec2) -> Vec2 {
        vec2(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Vec2 {
    type Output = Vec2;

    fn sub(self, other: Vec2) -> Vec2 {
        vec2(self.x - other.x, self.y - other.y)
    }
}

impl AddAssign for Vec2 {
    fn add_assign(&mut self, other: Vec2) {
        *self = *self + other;
    }
}

impl Mul<f32> for Vec2 {
    type Output = Vec2;

    fn mul(self, factor: f32) -> Vec2 {
        vec2(self.x * factor, self.y * factor)
    }
}

impl Neg for Vec2 {
    type Output = Vec2;

    fn neg(self) -> Vec2 {
        vec2(-self.x, -self.y)
    }
}
