use jni::Env;

use super::ItemStack;
use crate::{
    Aabb, EntityType, EquipmentSlot, Handle, HurtTime, Interpolation, Projectile, Rotation,
    SdkError, Size, Vec3, backend,
};

pub struct Entity(Handle);

impl Entity {
    pub(crate) fn new(handle: Handle) -> Self {
        Self(handle)
    }

    pub(super) fn handle(&self) -> &Handle {
        &self.0
    }

    pub fn skin(&self, env: &mut Env) -> Result<Option<crate::SkinImage>, SdkError> {
        backend()?.player_skin(env, &self.0)
    }

    pub fn is_same(&self, env: &mut Env, other: &Entity) -> Result<bool, SdkError> {
        Ok(env
            .is_same_object(&self.0, &other.0)
            .map_err(neon_jvm::JvmError::from)?)
    }

    pub fn id(&self, env: &mut Env) -> Result<i32, SdkError> {
        backend()?.entity_id(env, &self.0)
    }

    pub fn position(&self, env: &mut Env) -> Result<Vec3, SdkError> {
        backend()?.entity_position(env, &self.0)
    }

    pub fn server_position(&self, env: &mut Env) -> Result<Vec3, SdkError> {
        backend()?.entity_server_position(env, &self.0)
    }

    pub fn is_alive(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_is_alive(env, &self.0)
    }

    pub fn is_living(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_is_living(env, &self.0)
    }

    pub fn is_local_authoritative(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_is_local_authoritative(env, &self.0)
    }

    pub fn is_spectator(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_is_spectator(env, &self.0)
    }

    pub fn is_invisible(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_is_invisible(env, &self.0)
    }

    pub fn is_teammate(&self, env: &mut Env, other: &Entity) -> Result<bool, SdkError> {
        backend()?.entity_is_teammate(env, &self.0, &other.0)
    }

    pub fn hurt_time(&self, env: &mut Env) -> Result<HurtTime, SdkError> {
        backend()?.living_hurt_time(env, &self.0)
    }

    pub fn bounding_box(&self, env: &mut Env) -> Result<Aabb, SdkError> {
        backend()?.entity_bounding_box(env, &self.0)
    }

    pub fn previous_position(&self, env: &mut Env) -> Result<Vec3, SdkError> {
        backend()?.entity_previous_position(env, &self.0)
    }

    pub fn velocity(&self, env: &mut Env) -> Result<Vec3, SdkError> {
        backend()?.entity_velocity(env, &self.0)
    }

    pub fn set_velocity(&self, env: &mut Env, velocity: Vec3) -> Result<(), SdkError> {
        backend()?.entity_set_velocity(env, &self.0, velocity)
    }

    pub fn is_sprinting(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_is_sprinting(env, &self.0)
    }

    pub fn set_sprinting(&self, env: &mut Env, sprinting: bool) -> Result<(), SdkError> {
        backend()?.entity_set_sprinting(env, &self.0, sprinting)
    }

    pub fn ticks_existed(&self, env: &mut Env) -> Result<i32, SdkError> {
        backend()?.entity_ticks_existed(env, &self.0)
    }

    pub fn is_on_fire(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_is_on_fire(env, &self.0)
    }

    pub fn is_in_liquid(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_is_in_liquid(env, &self.0)
    }

    pub fn is_on_climbable(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_is_on_climbable(env, &self.0)
    }

    pub fn eye_position(&self, env: &mut Env) -> Result<Vec3, SdkError> {
        let position = self.position(env)?;
        let eye_height = backend()?.entity_eye_height(env, &self.0)?;

        Ok(Vec3 {
            y: position.y + f64::from(eye_height),
            ..position
        })
    }

    pub fn interpolated_eye_position(
        &self,
        env: &mut Env,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError> {
        let position = self.interpolated_position(env, partial_tick)?;
        let eye_height = backend()?.entity_eye_height(env, &self.0)?;

        Ok(Vec3 {
            y: position.y + f64::from(eye_height),
            ..position
        })
    }

    pub fn interpolation(&self, env: &mut Env, ticks: usize) -> Result<Interpolation, SdkError> {
        backend()?.entity_interpolation(env, &self.0, ticks)
    }

    pub fn is_remote_player(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_is_remote_player(env, &self.0)
    }

    pub fn interpolated_position(
        &self,
        env: &mut Env,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError> {
        backend()?.entity_interpolated_position(env, &self.0, partial_tick)
    }

    pub fn size(&self, env: &mut Env) -> Result<Size, SdkError> {
        backend()?.entity_size(env, &self.0)
    }

    pub fn rotation(&self, env: &mut Env) -> Result<Rotation, SdkError> {
        backend()?.entity_rotation(env, &self.0)
    }

    pub fn turn(&self, env: &mut Env, delta_yaw: f32, delta_pitch: f32) -> Result<(), SdkError> {
        backend()?.entity_turn(env, &self.0, delta_yaw, delta_pitch)
    }

    pub fn on_ground(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.entity_on_ground(env, &self.0)
    }

    pub fn name(&self, env: &mut Env) -> Result<String, SdkError> {
        backend()?.entity_name(env, &self.0)
    }

    pub fn display_name(&self, env: &mut Env) -> Result<String, SdkError> {
        backend()?.entity_display_name(env, &self.0)
    }

    pub fn entity_type(&self, env: &mut Env) -> Result<EntityType, SdkError> {
        backend()?.entity_type(env, &self.0)
    }

    pub fn projectile(&self, env: &mut Env) -> Result<Option<Projectile>, SdkError> {
        backend()?.entity_projectile(env, &self.0)
    }

    pub fn projectile_item(&self, env: &mut Env) -> Result<Option<Handle>, SdkError> {
        backend()?.entity_projectile_item(env, &self.0)
    }

    pub fn health(&self, env: &mut Env) -> Result<f32, SdkError> {
        backend()?.living_health(env, &self.0)
    }

    pub fn max_health(&self, env: &mut Env) -> Result<f32, SdkError> {
        backend()?.living_max_health(env, &self.0)
    }

    pub fn armor(&self, env: &mut Env) -> Result<i32, SdkError> {
        backend()?.living_armor(env, &self.0)
    }

    pub fn set_view_state(
        &self,
        env: &mut Env,
        previous: Vec3,
        current: Vec3,
        previous_rotation: Rotation,
        rotation: Rotation,
    ) -> Result<(), SdkError> {
        backend()?.entity_set_view_state(
            env,
            &self.0,
            previous,
            current,
            previous_rotation,
            rotation,
        )
    }

    pub fn equipment(
        &self,
        env: &mut Env,
        slot: EquipmentSlot,
    ) -> Result<Option<ItemStack>, SdkError> {
        Ok(backend()?
            .living_equipment(env, &self.0, slot)?
            .map(ItemStack::new))
    }

    pub fn health_ratio(&self, env: &mut Env) -> Result<(f32, f32), SdkError> {
        let hp = self.health(env)?.max(0.0);
        let max_hp = self.max_health(env)?;

        let ratio = if max_hp > 0.0 {
            (hp / max_hp).clamp(0.0, 1.0)
        } else {
            1.0
        };

        Ok((hp, ratio))
    }

    pub fn is_valid_target(&self, env: &mut Env, local: &Entity) -> Result<bool, SdkError> {
        Ok(self.is_living(env)?
            && !self.is_same(env, local)?
            && self.is_alive(env)?
            && !self.is_spectator(env)?)
    }

    pub fn is_valid_player(&self, env: &mut Env, local: &Entity) -> Result<bool, SdkError> {
        Ok(self.entity_type(env)? == EntityType::Player
            && !self.is_same(env, local)?
            && self.is_alive(env)?
            && !self.is_spectator(env)?)
    }
}
