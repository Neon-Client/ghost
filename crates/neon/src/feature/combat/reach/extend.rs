use neon_sdk::{BlockReach, EntityReach};

use crate::{
    feature::{Listed, NumberRange},
    settings,
};

pub(super) struct ExtendMode {
    entity: NumberRange,
    block: NumberRange,
    rolled: Rolled,
}

struct Rolled {
    entity: f64,
    block: f64,
}

impl ExtendMode {
    pub(super) fn new() -> Self {
        Self {
            entity: NumberRange::new("entity", "Entity reach", 3.0..=6.0, [3.0, 3.3]),
            block: NumberRange::new("block", "Block reach", 4.5..=7.0, [4.5, 4.5]),
            rolled: Rolled {
                entity: 3.0,
                block: 4.5,
            },
        }
    }

    pub(super) fn settings(&self, active: bool) -> Vec<Listed<'_>> {
        settings![self.entity => active, self.block => active]
    }

    pub(super) fn minimum_entity_reach(&self) -> f64 {
        *self.entity.get().start()
    }

    pub(super) fn on_tick(&mut self) {
        self.rolled = Rolled {
            entity: self.entity.sample(),
            block: self.block.sample(),
        };
    }

    pub(super) fn on_entity_reach(&self, event: &mut EntityReach) {
        event.distance = event.distance.max(self.rolled.entity);
    }

    pub(super) fn on_block_reach(&self, event: &mut BlockReach) {
        event.distance = event.distance.max(self.rolled.block);
    }
}
