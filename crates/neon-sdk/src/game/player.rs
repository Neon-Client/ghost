use std::ops::Deref;

use jni::Env;

use super::{Entity, ItemStack};
use crate::{Hand, Movement, SdkError, Vec3, backend};

pub struct LocalPlayer(Entity);

impl LocalPlayer {
    pub(super) fn new(entity: Entity) -> Self {
        Self(entity)
    }

    pub fn health(&self, env: &mut Env) -> Result<f32, SdkError> {
        backend()?.living_health(env, self.0.handle())
    }

    pub fn is_moving(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.player_is_moving(env, self.0.handle())
    }

    pub fn attack_cooldown(&self, env: &mut Env) -> Result<f32, SdkError> {
        backend()?.player_attack_cooldown(env, self.0.handle())
    }

    pub fn knockback_strength(&self, env: &mut Env) -> Result<f32, SdkError> {
        backend()?.player_knockback_strength(env, self.0.handle())
    }

    pub fn attribute_reach(&self, env: &mut Env) -> Result<f64, SdkError> {
        backend()?.player_attribute_reach(env, self.0.handle())
    }

    pub fn is_using_item(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.player_is_using_item(env, self.0.handle())
    }

    pub fn item_use_remaining(&self, env: &mut Env) -> Result<i32, SdkError> {
        backend()?.player_item_use_remaining(env, self.0.handle())
    }

    pub fn held_item(&self, env: &mut Env, hand: Hand) -> Result<Option<ItemStack>, SdkError> {
        Ok(backend()?
            .player_held_item(env, self.0.handle(), hand)?
            .map(ItemStack::new))
    }

    pub fn inherited_motion(&self, env: &mut Env) -> Result<Vec3, SdkError> {
        backend()?.player_inherited_motion(env, self.0.handle())
    }

    pub fn unbobbed_eye_position(
        &self,
        env: &mut Env,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError> {
        backend()?.player_unbobbed_eye_position(env, self.0.handle(), partial_tick)
    }

    pub fn movement(&self, env: &mut Env) -> Result<Option<Movement>, SdkError> {
        backend()?.player_movement(env, self.0.handle())
    }

    pub fn was_sprinting(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.player_was_sprinting(env, self.0.handle())
    }

    pub fn set_jump_delay(&self, env: &mut Env, ticks: i32) -> Result<(), SdkError> {
        backend()?.player_set_jump_delay(env, self.0.handle(), ticks)
    }

    pub fn send_attack_and_swing(&self, env: &mut Env, target: &Entity) -> Result<(), SdkError> {
        backend()?.player_send_attack_and_swing(env, self.0.handle(), target.handle())
    }

    pub fn selected_slot(&self, env: &mut Env) -> Result<i32, SdkError> {
        backend()?.player_selected_slot(env, self.0.handle())
    }

    pub fn select_slot(&self, env: &mut Env, slot: i32) -> Result<(), SdkError> {
        backend()?.player_select_slot(env, self.0.handle(), slot)
    }

    pub fn is_creative(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.player_is_creative(env, self.0.handle())
    }

    pub fn hotbar_item(&self, env: &mut Env, slot: i32) -> Result<Option<ItemStack>, SdkError> {
        Ok(backend()?
            .player_hotbar_item(env, self.0.handle(), slot)?
            .map(ItemStack::new))
    }

    pub fn inventory_item(&self, env: &mut Env, slot: i32) -> Result<Option<ItemStack>, SdkError> {
        self.hotbar_item(env, slot)
    }

    pub fn send_swing(&self, env: &mut Env) -> Result<(), SdkError> {
        backend()?.player_send_swing(env, self.0.handle())
    }
}

impl Deref for LocalPlayer {
    type Target = Entity;

    fn deref(&self) -> &Entity {
        &self.0
    }
}
