use neon_sdk::Vec3;

pub(super) struct Tracked {
    pub(super) position: Vec3,
    pub(super) previous: Vec3,
    pub(super) rendered: Vec3,
    steps: u32,
}

impl Tracked {
    pub(super) fn new(position: Vec3) -> Self {
        Self {
            position,
            previous: position,
            rendered: position,
            steps: 0,
        }
    }

    pub(super) fn move_to(&mut self, position: Vec3, steps: u32) {
        if self.position != position {
            self.steps = steps;
        }

        self.position = position;
    }

    pub(super) fn advance(&mut self) {
        self.previous = self.rendered;

        if self.steps > 0 {
            self.rendered = self
                .rendered
                .lerp(self.position, 1.0 / f64::from(self.steps));
            self.steps -= 1;
        }
    }
}
