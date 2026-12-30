use std::collections::HashMap;

use crate::id::Id;

const PRUNE_INTERVAL: u64 = 600;

pub mod easing {
    pub fn linear(progress: f32) -> f32 {
        progress
    }

    pub fn cubic_out(progress: f32) -> f32 {
        let remaining = 1.0 - progress;

        1.0 - remaining * remaining * remaining
    }
}

#[derive(Default)]
pub struct Animations {
    progress: HashMap<Id, Entry>,
}

struct Entry {
    value: f32,
    frame: u64,
}

impl Animations {
    pub fn animate(&mut self, id: Id, target: bool, seconds: f32, delta: f32, frame: u64) -> f32 {
        let goal = if target { 1.0 } else { 0.0 };
        let entry = self
            .progress
            .entry(id)
            .or_insert(Entry { value: goal, frame });

        entry.frame = frame;

        if seconds <= 0.0 {
            entry.value = goal;
        } else {
            let step = delta / seconds;

            entry.value = if target {
                (entry.value + step).min(1.0)
            } else {
                (entry.value - step).max(0.0)
            };
        }

        entry.value
    }

    pub fn prune(&mut self, frame: u64) {
        if !frame.is_multiple_of(PRUNE_INTERVAL) {
            return;
        }

        self.progress
            .retain(|_, entry| frame - entry.frame < PRUNE_INTERVAL);
    }
}
