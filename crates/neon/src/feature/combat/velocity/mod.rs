mod delay;
mod jump_reset;
mod normal;

use jni::Env;
use neon_sdk::{AttackEntity, ReceivePacket, SdkError, SendPacket};

pub use self::delay::take_sprint_reset;
use self::{delay::DelayMode, jump_reset::JumpResetMode, normal::NormalMode};
use crate::{
    feature::{Category, Choice, Feature, Listed, Metadata, Options},
    options, settings,
};

options! {
    pub enum VelocityMode {
        Normal = "Normal",
        Delay = "Delay",
        JumpReset = "Jump Reset",
    }
}

pub struct VelocityFeature {
    mode: Choice<VelocityMode>,
    normal: NormalMode,
    delay: DelayMode,
    jump_reset: JumpResetMode,
    active_mode: Option<VelocityMode>,
}

impl VelocityFeature {
    pub fn new() -> Self {
        Self {
            mode: Choice::new("mode", "Mode", VelocityMode::Normal),
            normal: NormalMode::new(),
            delay: DelayMode::new(),
            jump_reset: JumpResetMode::new(),
            active_mode: None,
        }
    }

    fn sync_mode(&mut self, env: &mut Env) -> Result<VelocityMode, SdkError> {
        let current = self.mode.get();

        if self.active_mode == Some(current) {
            return Ok(current);
        }

        if let Some(previous) = self.active_mode.replace(current) {
            self.disable_mode(env, previous)?;
        }

        Ok(current)
    }

    fn disable_mode(&mut self, env: &mut Env, mode: VelocityMode) -> Result<(), SdkError> {
        match mode {
            VelocityMode::Normal => self.normal.on_disable(env),
            VelocityMode::Delay => self.delay.on_disable(env),
            VelocityMode::JumpReset => self.jump_reset.on_disable(env),
        }
    }
}

impl Feature for VelocityFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "velocity",
            name: "Velocity",
            category: Category::Combat,
            description: "Modifies your knockback",
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().label().to_owned())
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        let mode = self.mode.get();
        let mut list = settings![self.mode];

        list.extend(self.normal.settings(mode == VelocityMode::Normal));
        list.extend(self.delay.settings(mode == VelocityMode::Delay));
        list.extend(self.jump_reset.settings(mode == VelocityMode::JumpReset));

        list
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        match self.sync_mode(env)? {
            VelocityMode::Normal => Ok(()),
            VelocityMode::Delay => self.delay.on_tick(env),
            VelocityMode::JumpReset => self.jump_reset.on_tick(env),
        }
    }

    fn on_receive_packet(
        &mut self,
        env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        match self.mode.get() {
            VelocityMode::Normal => self.normal.on_receive_packet(env, event),
            VelocityMode::Delay => self.delay.on_receive_packet(env, event),
            VelocityMode::JumpReset => self.jump_reset.on_receive_packet(env, event),
        }
    }

    fn on_send_packet(&mut self, env: &mut Env, event: &mut SendPacket) -> Result<(), SdkError> {
        match self.mode.get() {
            VelocityMode::Normal => self.normal.on_send_packet(env, event),
            VelocityMode::Delay | VelocityMode::JumpReset => Ok(()),
        }
    }

    fn on_attack(&mut self, env: &mut Env, _event: &mut AttackEntity) -> Result<(), SdkError> {
        match self.mode.get() {
            VelocityMode::Normal => Ok(()),
            VelocityMode::Delay => self.delay.on_attack(env),
            VelocityMode::JumpReset => Ok(()),
        }
    }

    fn on_post_attack(&mut self, env: &mut Env, _event: &mut AttackEntity) -> Result<(), SdkError> {
        match self.mode.get() {
            VelocityMode::Delay => self.delay.on_post_attack(env),
            VelocityMode::Normal | VelocityMode::JumpReset => Ok(()),
        }
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        self.active_mode = None;

        self.normal.on_disable(env)?;
        self.delay.on_disable(env)?;
        self.jump_reset.on_disable(env)?;

        Ok(())
    }
}
