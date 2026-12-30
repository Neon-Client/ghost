use std::any::Any;

use jni::Env;
use neon_sdk::{
    AdvanceTimer, AttackEntity, AttackSlowdown, BlockReach, Camera, EntityReach, GameTick,
    GameVersion, InboundPacketKind, InventoryMove, Level, LocalPlayer, ReceivePacket, SdkError,
    SendChatMessage, SendPacket,
};
use neon_ui::Ui;

use crate::{feature::Listed, render::Scene};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Combat,
    Movement,
    Visual,
    Player,
    Miscellaneous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub description: &'static str,
}

pub struct WorldFrame {
    pub camera: Camera,
    pub level: Level,
    pub local: LocalPlayer,
}

pub trait Feature: Any + Send {
    fn metadata(&self) -> Metadata;

    fn supports(&self, _version: GameVersion) -> bool {
        true
    }

    fn suffix(&self) -> Option<String> {
        None
    }

    fn enabled_by_default(&self) -> bool {
        false
    }

    fn hold_to_activate(&self) -> bool {
        false
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        Vec::new()
    }

    fn on_pre_tick(&mut self, _env: &mut Env, _event: &mut GameTick) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_tick(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_frame(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_send_chat(
        &mut self,
        _env: &mut Env,
        _event: &mut SendChatMessage,
    ) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_entity_reach(
        &mut self,
        _env: &mut Env,
        _event: &mut EntityReach,
    ) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_receive_packet(
        &mut self,
        _env: &mut Env,
        _event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_release_packet(
        &mut self,
        _env: &mut Env,
        _kind: &InboundPacketKind,
    ) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_send_packet(&mut self, _env: &mut Env, _event: &mut SendPacket) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_attack(&mut self, _env: &mut Env, _event: &mut AttackEntity) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_post_attack(
        &mut self,
        _env: &mut Env,
        _event: &mut AttackEntity,
    ) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_attack_slowdown(
        &mut self,
        _env: &mut Env,
        _event: &mut AttackSlowdown,
    ) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_inventory_move(
        &mut self,
        _env: &mut Env,
        _event: &mut InventoryMove,
    ) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_advance_timer(
        &mut self,
        _env: &mut Env,
        _event: &mut AdvanceTimer,
    ) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_block_reach(&mut self, _env: &mut Env, _event: &mut BlockReach) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_legacy_raytrace(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        Ok(())
    }

    fn on_overlay(&mut self, _ui: &mut Ui, _enabled: bool) {}

    fn on_hud(&mut self, _ui: &mut Ui) {}

    fn on_hud_foreground(&mut self, _ui: &mut Ui) {}

    fn on_render_world(
        &mut self,
        _env: &mut Env,
        _frame: &WorldFrame,
        _scene: &mut Scene,
    ) -> Result<(), SdkError> {
        Ok(())
    }
}

impl Category {
    pub const ALL: [Self; 5] = [
        Self::Combat,
        Self::Movement,
        Self::Visual,
        Self::Player,
        Self::Miscellaneous,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Combat => "Combat",
            Self::Movement => "Movement",
            Self::Visual => "Visual",
            Self::Player => "Player",
            Self::Miscellaneous => "Miscellaneous",
        }
    }

    pub fn icon(self) -> &'static str {
        use crate::ui::icons;

        match self {
            Self::Combat => icons::SWORDS,
            Self::Movement => icons::WIND,
            Self::Visual => icons::EYE,
            Self::Player => icons::USER,
            Self::Miscellaneous => icons::DATABASE,
        }
    }
}
