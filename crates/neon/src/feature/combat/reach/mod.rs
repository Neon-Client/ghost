mod extend;
mod uncertainty;

use jni::Env;
use neon_sdk::{AttackEntity, BlockReach, EntityReach, ReceivePacket, SdkError, SendPacket};

use self::{extend::ExtendMode, uncertainty::UncertaintyAbuseMode};
use crate::{
    feature::{self, Category, Choice, Feature, Listed, Metadata, Options},
    options, settings,
};

options! {
    pub enum ReachMode {
        Extend = "Extend",
        UncertaintyAbuse = "Uncertainty Abuse",
    }
}

pub struct ReachFeature {
    mode: Choice<ReachMode>,
    extend: ExtendMode,
    uncertainty: UncertaintyAbuseMode,
    active_mode: Option<ReachMode>,
}

impl ReachFeature {
    pub fn new() -> Self {
        Self {
            mode: Choice::new("mode", "Mode", ReachMode::Extend).description(
                "Extend is normal reach. Uncertainty Abuse only extends reach within the anticheat's position uncertainty",
            ),
            extend: ExtendMode::new(),
            uncertainty: UncertaintyAbuseMode::new(),
            active_mode: None,
        }
    }

    fn sync_mode(&mut self, env: &mut Env) -> Result<ReachMode, SdkError> {
        let current = self.mode.get();

        if self.active_mode.replace(current) == Some(ReachMode::UncertaintyAbuse)
            && current != ReachMode::UncertaintyAbuse
        {
            self.uncertainty.on_disable(env)?;
        }

        Ok(current)
    }

    fn minimum_entity_reach(&self) -> f64 {
        match self.mode.get() {
            ReachMode::Extend => self.extend.minimum_entity_reach(),
            ReachMode::UncertaintyAbuse => 3.0,
        }
    }
}

impl Feature for ReachFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "reach",
            name: "Reach",
            category: Category::Combat,
            description: "Extends entity and block interaction reach",
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().label().to_owned())
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        let mode = self.mode.get();
        let mut list = settings![self.mode];

        list.extend(self.extend.settings(mode == ReachMode::Extend));
        list.extend(
            self.uncertainty
                .settings(mode == ReachMode::UncertaintyAbuse),
        );

        list
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        match self.sync_mode(env)? {
            ReachMode::Extend => {
                self.extend.on_tick();

                Ok(())
            }

            ReachMode::UncertaintyAbuse => self.uncertainty.on_tick(env),
        }
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        self.active_mode = None;

        self.uncertainty.on_disable(env)
    }

    fn on_entity_reach(&mut self, env: &mut Env, event: &mut EntityReach) -> Result<(), SdkError> {
        match self.mode.get() {
            ReachMode::Extend => {
                self.extend.on_entity_reach(event);

                Ok(())
            }

            ReachMode::UncertaintyAbuse => self.uncertainty.on_entity_reach(env, event),
        }
    }

    fn on_receive_packet(
        &mut self,
        env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        match self.mode.get() {
            ReachMode::Extend => Ok(()),
            ReachMode::UncertaintyAbuse => self.uncertainty.on_receive_packet(env, event),
        }
    }

    fn on_send_packet(&mut self, env: &mut Env, event: &mut SendPacket) -> Result<(), SdkError> {
        match self.mode.get() {
            ReachMode::Extend => Ok(()),
            ReachMode::UncertaintyAbuse => self.uncertainty.on_send_packet(env, event),
        }
    }

    fn on_attack(&mut self, env: &mut Env, event: &mut AttackEntity) -> Result<(), SdkError> {
        match self.mode.get() {
            ReachMode::Extend => Ok(()),
            ReachMode::UncertaintyAbuse => self.uncertainty.on_attack(env, event),
        }
    }

    fn on_block_reach(&mut self, _env: &mut Env, event: &mut BlockReach) -> Result<(), SdkError> {
        if self.mode.get() == ReachMode::Extend {
            self.extend.on_block_reach(event);
        }

        Ok(())
    }
}

pub fn entity_reach() -> f64 {
    feature::with_enabled::<ReachFeature, _>(|feature| feature.minimum_entity_reach())
        .unwrap_or(3.0)
}
