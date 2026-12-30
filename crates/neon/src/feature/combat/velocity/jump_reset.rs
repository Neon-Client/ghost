use jni::Env;
use neon_sdk::{
    InboundPacketKind, Minecraft, MovementInputOverride, ReceivePacket, SdkError,
    set_movement_input_override,
};

use crate::{
    feature::{Listed, Number, Unit},
    settings,
};

const WINDOW: i32 = 3;

pub(super) struct JumpResetMode {
    chance: Number<i32>,
    window: i32,
    forcing_jump: bool,
}

impl JumpResetMode {
    pub(super) fn new() -> Self {
        Self {
            chance: Number::new("jump_reset_chance", "Chance", 0..=100, 100)
                .unit(Unit::Percentage)
                .description("How often to jump when you take knockback"),
            window: 0,
            forcing_jump: false,
        }
    }

    pub(super) fn settings(&self, active: bool) -> Vec<Listed<'_>> {
        settings![self.chance => active]
    }

    pub(super) fn on_receive_packet(
        &mut self,
        env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        let InboundPacketKind::Velocity { entity } = event.kind else {
            return Ok(());
        };

        let Some(player) = Minecraft::get(env)?.player(env)? else {
            return Ok(());
        };

        if entity == player.id(env)? {
            self.window = WINDOW;
        }

        Ok(())
    }

    pub(super) fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        self.release_jump();

        if self.window == 0 {
            return Ok(());
        }

        self.window -= 1;

        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            self.window = 0;
            return Ok(());
        };

        let hurt = player.hurt_time(env)?;

        if hurt.duration <= 0 || hurt.remaining != hurt.duration {
            return Ok(());
        }

        self.window = 0;

        if !player.on_ground(env)?
            || minecraft.has_screen(env)?
            || fastrand::i32(0..100) >= self.chance.get()
        {
            return Ok(());
        }

        self.forcing_jump = true;
        set_movement_input_override(MovementInputOverride {
            force_forward: false,
            force_jump: true,
        });

        Ok(())
    }

    pub(super) fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.window = 0;
        self.release_jump();

        Ok(())
    }

    fn release_jump(&mut self) {
        if self.forcing_jump {
            self.forcing_jump = false;
            set_movement_input_override(MovementInputOverride::default());
        }
    }
}
