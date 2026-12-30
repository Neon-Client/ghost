use std::{
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};

static DELTA_MS: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ease {
    Linear,
    QuadOut,
    CubicOut,
    CircOut,
    BackOut,
}

#[derive(Clone, Copy, Debug)]
pub struct Animator {
    value: f32,
    target: f32,
    start: f32,
    progress: f32,
    duration: f32,
    easing: Ease,
}

impl Ease {
    pub fn apply(self, t: f32) -> f32 {
        match self {
            Self::Linear => t,
            Self::QuadOut => -t * (t - 2.0),

            Self::CubicOut => {
                let t = t - 1.0;

                t * t * t + 1.0
            }

            Self::CircOut => {
                let t = t - 1.0;

                (1.0 - t * t).sqrt()
            }

            Self::BackOut => {
                let t = t - 1.0;

                const OVERSHOOT: f32 = 1.70158;

                t * t * ((OVERSHOOT + 1.0) * t + OVERSHOOT) + 1.0
            }
        }
    }
}

impl Animator {
    pub const fn new(duration: f32, easing: Ease) -> Self {
        Self {
            value: 0.0,
            target: 0.0,
            start: 0.0,
            progress: 1.0,
            duration,
            easing,
        }
    }

    pub const fn linear(duration: f32) -> Self {
        Self::new(duration, Ease::Linear)
    }

    pub fn with_value(mut self, value: f32) -> Self {
        self.value(value);
        self
    }

    pub fn update(&mut self) -> &mut Self {
        self.advance(delta())
    }

    pub fn advance(&mut self, milliseconds: f32) -> &mut Self {
        if self.progress < 1.0 {
            self.progress += milliseconds / self.duration;

            if self.progress >= 1.0 {
                self.progress = 1.0;
                self.value = self.target;
            } else {
                self.value =
                    self.start + (self.target - self.start) * self.easing.apply(self.progress);
            }
        } else {
            self.value = self.target;
        }

        self
    }

    pub fn get(&self) -> f32 {
        self.value
    }

    pub fn set(&mut self, forward: bool) -> &mut Self {
        self.target(if forward { 1.0 } else { 0.0 })
    }

    pub fn target(&mut self, target: f32) -> &mut Self {
        let target = target.clamp(0.0, 1.0);

        if self.target != target {
            self.start = self.value;
            self.target = target;
            self.progress = 0.0;
        }

        self
    }

    pub fn target_value(&self) -> f32 {
        self.target
    }

    pub fn value(&mut self, value: f32) -> &mut Self {
        let value = value.clamp(0.0, 1.0);

        self.value = value;
        self.start = value;
        self.target = value;
        self.progress = 1.0;

        self
    }

    pub fn is_done(&self) -> bool {
        self.progress >= 1.0
    }
}

pub fn delta() -> f32 {
    f32::from_bits(DELTA_MS.load(Ordering::Relaxed))
}

pub fn set_delta(milliseconds: f32) {
    DELTA_MS.store(milliseconds.to_bits(), Ordering::Relaxed);
}

pub fn millis() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();

    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub fn wall_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub fn smooth(current: f32, target: f32, speed: f32) -> f32 {
    if current < 0.0 {
        return target;
    }

    let factor = 1.0 - (-delta() / speed).exp();
    let result = current + (target - current) * factor;

    if (result - target).abs() < 0.05 {
        target
    } else {
        result
    }
}
