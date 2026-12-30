use std::ops::RangeInclusive;

use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::feature::{RangeControl, Scalar, Setting, Unit, Widget};

pub struct NumberRange<T = f64> {
    id: &'static str,
    name: &'static str,
    description: Option<&'static str>,
    bounds: RangeInclusive<T>,
    step: Option<T>,
    unit: Unit,
    ends: Mutex<[T; 2]>,
}

impl<T: Copy> NumberRange<T> {
    pub const fn new(
        id: &'static str,
        name: &'static str,
        bounds: RangeInclusive<T>,
        ends: [T; 2],
    ) -> Self {
        Self {
            id,
            name,
            description: None,
            bounds,
            step: None,
            unit: Unit::Number,
            ends: Mutex::new(ends),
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
}

impl<T: Scalar> NumberRange<T> {
    pub fn get(&self) -> RangeInclusive<T> {
        let [low, high] = *self.ends.lock();

        low..=high
    }

    pub fn ends(&self) -> [T; 2] {
        *self.ends.lock()
    }

    pub fn set_ends(&self, ends: [T; 2]) {
        let [low, high] =
            ends.map(|end| end.clamp_between(*self.bounds.start(), *self.bounds.end()));

        *self.ends.lock() = [low.min_value(high), low.max_value(high)];
    }

    pub fn step_size(&self) -> f64 {
        self.step.map_or(T::DEFAULT_STEP, T::to_f64)
    }

    pub fn sample(&self) -> T {
        let [low, high] = *self.ends.lock();

        T::sample_between(low, high)
    }
}

impl<T: Scalar> RangeControl for NumberRange<T> {
    fn name(&self) -> &'static str {
        self.name
    }

    fn ends(&self) -> [f64; 2] {
        self.ends().map(T::to_f64)
    }

    fn set_ends(&self, ends: [f64; 2]) {
        self.set_ends(ends.map(T::from_f64));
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

impl<T: Scalar> Setting for NumberRange<T> {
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
        Widget::Range(self)
    }

    fn save(&self) -> Value {
        let [low, high] = *self.ends.lock();

        json!([low.to_json(), high.to_json()])
    }

    fn load(&self, saved: &Value) -> bool {
        let Some([low, high]) = saved.as_array().and_then(|values| match values.as_slice() {
            [first, second] => Some([T::from_json(first)?, T::from_json(second)?]),
            _ => None,
        }) else {
            return false;
        };

        self.set_ends([low, high]);

        true
    }
}
