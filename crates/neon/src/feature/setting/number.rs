use std::ops::RangeInclusive;

use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::feature::{NumberControl, Setting, Widget};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Number,
    Ticks,
    Milliseconds,
    Seconds,
    Percentage,
    Degrees,
}

pub trait Scalar: Copy + PartialOrd + Send + Sync + 'static {
    const DEFAULT_STEP: f64;
    const IS_WHOLE: bool;

    fn to_f64(self) -> f64;

    fn from_f64(value: f64) -> Self;

    fn clamp_between(self, min: Self, max: Self) -> Self;

    fn min_value(self, other: Self) -> Self;

    fn max_value(self, other: Self) -> Self;

    fn sample_between(low: Self, high: Self) -> Self;

    fn to_json(self) -> Value;

    fn from_json(value: &Value) -> Option<Self>;
}

pub struct Number<T = f64> {
    id: &'static str,
    name: &'static str,
    description: Option<&'static str>,
    bounds: RangeInclusive<T>,
    step: Option<T>,
    unit: Unit,
    uncapped: bool,
    value: Mutex<T>,
}

impl Unit {
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Number => "",
            Self::Ticks => "t",
            Self::Milliseconds => "ms",
            Self::Seconds => "s",
            Self::Percentage => "%",
            Self::Degrees => "°",
        }
    }
}

impl Scalar for i32 {
    const DEFAULT_STEP: f64 = 1.0;
    const IS_WHOLE: bool = true;

    fn to_f64(self) -> f64 {
        f64::from(self)
    }

    fn from_f64(value: f64) -> Self {
        value.round() as Self
    }

    fn clamp_between(self, min: Self, max: Self) -> Self {
        self.clamp(min, max)
    }

    fn min_value(self, other: Self) -> Self {
        self.min(other)
    }

    fn max_value(self, other: Self) -> Self {
        self.max(other)
    }

    fn sample_between(low: Self, high: Self) -> Self {
        if low >= high {
            low
        } else {
            fastrand::i32(low..=high)
        }
    }

    fn to_json(self) -> Value {
        json!(self)
    }

    fn from_json(value: &Value) -> Option<Self> {
        value
            .as_i64()
            .and_then(|v| Self::try_from(v).ok())
            .or_else(|| value.as_f64().map(|v| v.round() as Self))
    }
}

impl Scalar for f32 {
    const DEFAULT_STEP: f64 = 0.01;
    const IS_WHOLE: bool = false;

    fn to_f64(self) -> f64 {
        f64::from(self)
    }

    fn from_f64(value: f64) -> Self {
        value as Self
    }

    fn clamp_between(self, min: Self, max: Self) -> Self {
        self.clamp(min, max)
    }

    fn min_value(self, other: Self) -> Self {
        self.min(other)
    }

    fn max_value(self, other: Self) -> Self {
        self.max(other)
    }

    fn sample_between(low: Self, high: Self) -> Self {
        low + fastrand::f32() * (high - low)
    }

    fn to_json(self) -> Value {
        json!(self)
    }

    fn from_json(value: &Value) -> Option<Self> {
        value.as_f64().map(|v| v as Self)
    }
}

impl Scalar for f64 {
    const DEFAULT_STEP: f64 = 0.01;
    const IS_WHOLE: bool = false;

    fn to_f64(self) -> f64 {
        self
    }

    fn from_f64(value: f64) -> Self {
        value
    }

    fn clamp_between(self, min: Self, max: Self) -> Self {
        self.clamp(min, max)
    }

    fn min_value(self, other: Self) -> Self {
        self.min(other)
    }

    fn max_value(self, other: Self) -> Self {
        self.max(other)
    }

    fn sample_between(low: Self, high: Self) -> Self {
        low + fastrand::f64() * (high - low)
    }

    fn to_json(self) -> Value {
        json!(self)
    }

    fn from_json(value: &Value) -> Option<Self> {
        value.as_f64()
    }
}

impl<T: Copy> Number<T> {
    pub const fn new(
        id: &'static str,
        name: &'static str,
        bounds: RangeInclusive<T>,
        value: T,
    ) -> Self {
        Self {
            id,
            name,
            description: None,
            bounds,
            step: None,
            unit: Unit::Number,
            uncapped: false,
            value: Mutex::new(value),
        }
    }

    pub const fn description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    pub const fn step(mut self, step: T) -> Self {
        self.step = Some(step);
        self
    }

    pub const fn unit(mut self, unit: Unit) -> Self {
        self.unit = unit;
        self
    }

    pub const fn uncapped(mut self) -> Self {
        self.uncapped = true;
        self
    }
}

impl<T: Scalar> Number<T> {
    pub fn get(&self) -> T {
        *self.value.lock()
    }

    pub fn set(&self, value: T) {
        let capped = if self.uncapped {
            value
        } else {
            value.min_value(*self.bounds.end())
        };

        *self.value.lock() = capped.max_value(*self.bounds.start());
    }

    pub fn step_size(&self) -> f64 {
        self.step.map_or(T::DEFAULT_STEP, T::to_f64)
    }
}

impl<T: Scalar> NumberControl for Number<T> {
    fn name(&self) -> &'static str {
        self.name
    }

    fn get(&self) -> f64 {
        self.get().to_f64()
    }

    fn set(&self, value: f64) {
        self.set(T::from_f64(value));
    }

    fn bounds(&self) -> (f64, f64) {
        (self.bounds.start().to_f64(), self.bounds.end().to_f64())
    }

    fn step_size(&self) -> f64 {
        self.step_size()
    }

    fn is_whole(&self) -> bool {
        T::IS_WHOLE
    }

    fn unit(&self) -> Unit {
        self.unit
    }
}

impl<T: Scalar> Setting for Number<T> {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn description(&self) -> Option<&'static str> {
        self.description
    }

    fn widget(&self) -> Widget<'_> {
        Widget::Number(self)
    }

    fn save(&self) -> Value {
        self.get().to_json()
    }

    fn load(&self, saved: &Value) -> bool {
        T::from_json(saved).map(|value| self.set(value)).is_some()
    }
}

pub fn format_number(number: f64, whole: bool) -> String {
    if whole {
        return format!("{}", number.round() as i64);
    }

    let formatted = format!("{number:.4}");

    if formatted.contains('.') {
        formatted
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    } else {
        formatted
    }
}
