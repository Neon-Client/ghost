use jni::Env;

use super::{Entity, Level};
use crate::{
    BlockPos, CrossbowProjectile, Enchantment, Handle, ItemEnchantment, ItemKind, PotionEffect,
    SdkError, backend,
};

pub struct ItemStack(Handle);

impl ItemStack {
    pub(super) fn new(handle: Handle) -> Self {
        Self(handle)
    }

    pub fn into_handle(self) -> Handle {
        self.0
    }

    pub fn handle(&self) -> &Handle {
        &self.0
    }

    pub fn count(&self, env: &mut Env) -> Result<i32, SdkError> {
        backend()?.item_count(env, &self.0)
    }

    pub fn durability_ratio(&self, env: &mut Env) -> Result<Option<f32>, SdkError> {
        backend()?.item_durability(env, &self.0)
    }

    pub fn enchantments(&self, env: &mut Env) -> Result<Vec<ItemEnchantment>, SdkError> {
        backend()?.item_enchantments(env, &self.0)
    }

    pub fn potion_effects(&self, env: &mut Env) -> Result<Vec<PotionEffect>, SdkError> {
        backend()?.item_potion_effects(env, &self.0)
    }

    pub fn kind(&self, env: &mut Env) -> Result<ItemKind, SdkError> {
        backend()?.item_kind(env, &self.0)
    }

    pub fn use_duration(&self, env: &mut Env, user: &Entity) -> Result<i32, SdkError> {
        backend()?.item_use_duration(env, &self.0, user.handle())
    }

    pub fn crossbow_projectile(
        &self,
        env: &mut Env,
    ) -> Result<Option<CrossbowProjectile>, SdkError> {
        backend()?.item_crossbow_projectile(env, &self.0)
    }

    pub fn mining_speed(
        &self,
        env: &mut Env,
        level: &Level,
        position: BlockPos,
    ) -> Result<f32, SdkError> {
        backend()?.item_mining_speed(env, &self.0, level.handle(), position)
    }

    pub fn enchantment_level(
        &self,
        env: &mut Env,
        level: &Level,
        enchantment: Enchantment,
    ) -> Result<i32, SdkError> {
        backend()?.item_enchantment_level(env, &self.0, level.handle(), enchantment)
    }
}
