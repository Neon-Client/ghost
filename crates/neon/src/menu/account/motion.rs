use std::collections::HashMap;

use neon_ui::Color;

use crate::ui::animation::{self, Animator, Ease};

const SETTLE_MS: f32 = 55.0;
const SNAP: f32 = 0.004;

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub enum Slot {
    ButtonFill(&'static str),
    ButtonText(&'static str),
    ButtonPress(&'static str),
    IconFill(&'static str),
    IconTint(&'static str),
    FieldFill,
    FieldFocus,
    TabPill,
    TabTint(usize),
    RowFill(u64),
    RowTop(u64),
    RowEntrance(u64),
    RowRemove(u64),
}

#[derive(Default)]
pub struct Motion {
    values: HashMap<Slot, f32>,
    colors: HashMap<Slot, [f32; 4]>,
}

pub struct Entrance<K> {
    shown: Option<K>,
    progress: Animator,
}

impl Motion {
    pub fn reset(&mut self) {
        self.values.clear();
        self.colors.clear();
    }

    pub fn value(&mut self, slot: Slot, target: f32) -> f32 {
        self.value_from(slot, target, target)
    }

    pub fn value_from(&mut self, slot: Slot, start: f32, target: f32) -> f32 {
        let value = self.values.entry(slot).or_insert(start);

        *value = approach(*value, target);

        *value
    }

    pub fn color(&mut self, slot: Slot, target: Color) -> Color {
        let target = target.to_array().map(f32::from);
        let current = self.colors.entry(slot).or_insert(target);

        for (channel, wanted) in current.iter_mut().zip(target) {
            *channel = approach(*channel, wanted);
        }

        let [red, green, blue, alpha] = current.map(|channel| channel.round() as u8);

        Color::rgba(red, green, blue, alpha)
    }
}

impl<K: Copy + PartialEq> Entrance<K> {
    pub fn new() -> Self {
        Self {
            shown: None,
            progress: Animator::new(200.0, Ease::CubicOut),
        }
    }

    pub fn follow(&mut self, wanted: K) -> f32 {
        if self.shown != Some(wanted) {
            self.shown = Some(wanted);
            self.progress.value(0.0).target(1.0);
        }

        self.progress.update().get()
    }
}

fn approach(current: f32, target: f32) -> f32 {
    let next = current + (target - current) * (1.0 - (-animation::delta() / SETTLE_MS).exp());

    if (next - target).abs() < SNAP {
        target
    } else {
        next
    }
}
