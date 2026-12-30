use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    Member, call_bool, call_double, call_float, call_method, call_object, call_string, field_bool,
    field_double, field_float, field_int, field_object, set_field_float, set_field_int,
};
use neon_sdk::{
    Aabb, EntityType, GameVersion, Handle, HurtTime, Interpolation, Movement, Projectile,
    ProjectileKind, Rotation, SdkError, Size, Vec3,
};

use super::{ModernBackend, non_null};
use crate::{camera, mappings::MOJANG, movement};

impl ModernBackend {
    pub(super) fn local_player(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        self.optional_field(env, minecraft, &MOJANG.client.player)
    }

    pub(super) fn entity_id(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError> {
        Ok(call_method(env, entity, &MOJANG.entity.get_id, &[])?.i()?)
    }

    pub(super) fn entity_server_position(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Vec3, SdkError> {
        env.with_local_frame(4, |env| {
            let codec = call_object(env, entity, &MOJANG.entity.position_codec)?;
            let base = call_object(env, &codec, &MOJANG.network.get_codec_base)?;

            camera::vector(env, &base)
        })
    }

    pub(super) fn entity_is_alive(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &MOJANG.entity.is_alive)?
            && !call_bool(env, entity, &MOJANG.entity.is_removed)?)
    }

    pub(super) fn entity_is_living(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(self
            .classes
            .is_instance(env, entity, "net.minecraft.world.entity.LivingEntity")?)
    }

    pub(super) fn entity_is_local_authoritative(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(
            env,
            entity,
            &MOJANG.entity.is_local_instance_authoritative,
        )?)
    }

    pub(super) fn entity_is_spectator(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &MOJANG.entity.is_spectator)?)
    }

    pub(super) fn entity_is_invisible(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &MOJANG.entity.is_invisible)?)
    }

    pub(super) fn entity_is_teammate(
        &self,
        env: &mut Env,
        entity: &JObject,
        other: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_method(
            env,
            entity,
            &MOJANG.entity.is_allied_to,
            &[JValue::Object(other)],
        )?
        .z()?)
    }

    pub(super) fn living_hurt_time(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<HurtTime, SdkError> {
        Ok(HurtTime {
            remaining: field_int(env, entity, &MOJANG.entity.hurt_time)?,
            duration: field_int(env, entity, &MOJANG.entity.hurt_duration)?,
        })
    }

    pub(super) fn player_is_moving(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let input = field_object(env, player, &MOJANG.entity.input)?;

            if input.is_null() {
                return Ok(false);
            }

            let vector = call_object(env, &input, &MOJANG.client.move_vector)?;

            Ok(field_float(env, &vector, &MOJANG.world.vec2_x)? != 0.0
                || field_float(env, &vector, &MOJANG.world.vec2_y)? != 0.0)
        })
    }

    pub(super) fn player_is_using_item(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, player, &MOJANG.entity.is_using_item)?)
    }

    pub(super) fn player_attribute_reach(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<f64, SdkError> {
        env.with_local_frame(4, |env| {
            let attribute = self
                .classes
                .static_field(env, &MOJANG.entity.entity_reach_attribute)?
                .l()?;

            Ok(call_method(
                env,
                player,
                &MOJANG.entity.get_attribute_value,
                &[JValue::Object(&attribute)],
            )?
            .d()?)
        })
    }

    pub(super) fn player_knockback_strength(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<f32, SdkError> {
        env.with_local_frame(16, |env| {
            let attribute = self
                .classes
                .static_field(env, &MOJANG.entity.attack_knockback)?
                .l()?;
            let base = call_method(
                env,
                player,
                &MOJANG.entity.get_attribute_value,
                &[JValue::Object(&attribute)],
            )?
            .d()?;

            let stack = call_object(env, player, &MOJANG.entity.get_main_hand_item)?;

            if stack.is_null() || call_bool(env, &stack, &MOJANG.entity.item_stack_is_empty)? {
                return Ok(base as f32);
            }

            let level = call_object(env, player, &MOJANG.entity.entity_level)?;
            let registries = call_object(env, &level, &MOJANG.entity.registry_access)?;
            let registry_key = self
                .classes
                .static_field(env, &MOJANG.entity.enchantment_registry)?
                .l()?;

            let enchantments = call_method(
                env,
                &registries,
                &MOJANG.entity.lookup_or_throw,
                &[JValue::Object(&registry_key)],
            )?
            .l()?;
            let knockback_key = self
                .classes
                .static_field(env, &MOJANG.entity.knockback_enchantment)?
                .l()?;

            let knockback = call_method(
                env,
                &enchantments,
                &MOJANG.entity.holder_getter_get,
                &[JValue::Object(&knockback_key)],
            )?
            .l()?;

            if !call_bool(env, &knockback, &MOJANG.network.optional_is_present)? {
                return Ok(base as f32);
            }

            let knockback = call_object(env, &knockback, &MOJANG.network.optional_get)?;
            let enchantment_level = self
                .classes
                .call_static(
                    env,
                    &MOJANG.entity.item_enchantment_level,
                    &[JValue::Object(&knockback), JValue::Object(&stack)],
                )?
                .i()?;

            Ok((base + f64::from(enchantment_level)) as f32)
        })
    }

    pub(super) fn player_attack_cooldown(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<f32, SdkError> {
        Ok(call_method(
            env,
            player,
            &MOJANG.entity.get_attack_strength_scale,
            &[JValue::Float(0.0)],
        )?
        .f()?)
    }

    pub(super) fn player_movement(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<Option<Movement>, SdkError> {
        movement::movement(env, player)
    }

    pub(super) fn player_was_sprinting(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(field_bool(env, player, &MOJANG.entity.was_sprinting)?)
    }

    pub(super) fn player_set_jump_delay(
        &self,
        env: &mut Env,
        player: &JObject,
        ticks: i32,
    ) -> Result<(), SdkError> {
        Ok(set_field_int(
            env,
            player,
            &MOJANG.entity.no_jump_delay,
            ticks,
        )?)
    }

    pub(super) fn player_send_attack_and_swing(
        &self,
        env: &mut Env,
        player: &JObject,
        target: &JObject,
    ) -> Result<(), SdkError> {
        env.with_local_frame(8, |env| {
            let connection = field_object(env, player, &MOJANG.entity.connection)?;

            if connection.is_null() {
                return Ok(());
            }

            let target_id = call_method(env, target, &MOJANG.entity.get_id, &[])?.i()?;
            let attack_packet = self.classes.new_object(
                env,
                &MOJANG.network.new_attack_packet,
                &[JValue::Int(target_id)],
            )?;
            let swing_packet = self.swing_packet(env)?;

            call_method(
                env,
                &connection,
                &MOJANG.network.listener_send,
                &[JValue::Object(&attack_packet)],
            )?;
            call_method(
                env,
                &connection,
                &MOJANG.network.listener_send,
                &[JValue::Object(&swing_packet)],
            )?;

            Ok(())
        })
    }

    pub(super) fn player_send_swing(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let connection = field_object(env, player, &MOJANG.entity.connection)?;

            if connection.is_null() {
                return Ok(());
            }

            let swing_packet = self.swing_packet(env)?;

            call_method(
                env,
                &connection,
                &MOJANG.network.listener_send,
                &[JValue::Object(&swing_packet)],
            )?;

            Ok(())
        })
    }

    fn swing_packet<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>, SdkError> {
        if self.version != GameVersion::V26_2 {
            return Ok(self
                .classes
                .static_field(env, &MOJANG.network.punch_instance)?
                .l()?);
        }

        let hand = self
            .classes
            .static_field(env, &MOJANG.network.main_hand)?
            .l()?;

        Ok(self.classes.new_object(
            env,
            &MOJANG.network.new_swing_packet,
            &[JValue::Object(&hand)],
        )?)
    }

    pub(super) fn entity_bounding_box(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Aabb, SdkError> {
        env.with_local_frame(4, |env| {
            let bounds = call_object(env, entity, &MOJANG.entity.get_bounding_box)?;

            movement::aabb(env, &bounds)
        })
    }

    pub(super) fn entity_velocity(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Vec3, SdkError> {
        env.with_local_frame(4, |env| {
            let velocity = call_object(env, entity, &MOJANG.entity.delta_movement)?;

            camera::vector(env, &velocity)
        })
    }

    pub(super) fn entity_set_velocity(
        &self,
        env: &mut Env,
        entity: &JObject,
        velocity: Vec3,
    ) -> Result<(), SdkError> {
        call_method(
            env,
            entity,
            &MOJANG.entity.set_delta_movement,
            &[
                JValue::Double(velocity.x),
                JValue::Double(velocity.y),
                JValue::Double(velocity.z),
            ],
        )?;

        Ok(())
    }

    pub(super) fn entity_eye_height(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<f32, SdkError> {
        Ok(call_float(env, entity, &MOJANG.entity.get_eye_height)?)
    }

    pub(super) fn entity_is_sprinting(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &MOJANG.entity.is_sprinting)?)
    }

    pub(super) fn entity_set_sprinting(
        &self,
        env: &mut Env,
        entity: &JObject,
        sprinting: bool,
    ) -> Result<(), SdkError> {
        call_method(
            env,
            entity,
            &MOJANG.entity.set_sprinting,
            &[JValue::Bool(sprinting)],
        )?;

        Ok(())
    }

    pub(super) fn entity_ticks_existed(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<i32, SdkError> {
        Ok(field_int(env, entity, &MOJANG.entity.tick_count)?)
    }

    pub(super) fn entity_is_on_fire(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &MOJANG.entity.is_on_fire)?)
    }

    pub(super) fn entity_is_in_liquid(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &MOJANG.entity.is_in_liquid)?)
    }

    pub(super) fn entity_is_on_climbable(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        if !self
            .classes
            .is_instance(env, entity, "net.minecraft.world.entity.LivingEntity")?
        {
            return Ok(false);
        }

        Ok(call_bool(env, entity, &MOJANG.entity.on_climbable)?)
    }

    pub(super) fn entity_previous_position(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Vec3, SdkError> {
        Ok(Vec3 {
            x: field_double(env, entity, &MOJANG.entity.x_old)?,
            y: field_double(env, entity, &MOJANG.entity.y_old)?,
            z: field_double(env, entity, &MOJANG.entity.z_old)?,
        })
    }

    pub(super) fn entity_interpolation(
        &self,
        env: &mut Env,
        entity: &JObject,
        ticks: usize,
    ) -> Result<Interpolation, SdkError> {
        movement::interpolation(env, &self.classes, self.version, entity, ticks)
    }

    pub(super) fn entity_is_remote_player(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(self
            .classes
            .is_instance(env, entity, "net.minecraft.client.player.RemotePlayer")?)
    }

    pub(super) fn entity_position(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Vec3, SdkError> {
        Ok(Vec3 {
            x: call_double(env, entity, &MOJANG.entity.get_x)?,
            y: call_double(env, entity, &MOJANG.entity.get_y)?,
            z: call_double(env, entity, &MOJANG.entity.get_z)?,
        })
    }

    pub(super) fn entity_interpolated_position(
        &self,
        env: &mut Env,
        entity: &JObject,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError> {
        env.with_local_frame(4, |env| {
            let position = call_method(
                env,
                entity,
                &MOJANG.entity.get_position,
                &[JValue::Float(partial_tick)],
            )?
            .l()?;

            camera::vector(env, &position)
        })
    }

    pub(super) fn entity_size(&self, env: &mut Env, entity: &JObject) -> Result<Size, SdkError> {
        Ok(Size {
            width: call_float(env, entity, &MOJANG.entity.get_bb_width)?,
            height: call_float(env, entity, &MOJANG.entity.get_bb_height)?,
        })
    }

    pub(super) fn entity_rotation(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Rotation, SdkError> {
        Ok(Rotation {
            yaw: call_float(env, entity, &MOJANG.entity.get_y_rot)?,
            pitch: call_float(env, entity, &MOJANG.entity.get_x_rot)?,
        })
    }

    pub(super) fn entity_turn(
        &self,
        env: &mut Env,
        entity: &JObject,
        delta_yaw: f32,
        delta_pitch: f32,
    ) -> Result<(), SdkError> {
        let turn = |rotation: Rotation| {
            Rotation::new(rotation.yaw + delta_yaw, rotation.pitch + delta_pitch).clamp_pitch()
        };
        let current = turn(self.entity_rotation(env, entity)?);
        let previous = turn(Rotation {
            yaw: field_float(env, entity, &MOJANG.entity.y_rot_o)?,
            pitch: field_float(env, entity, &MOJANG.entity.x_rot_o)?,
        });

        for (member, value) in [
            (&MOJANG.entity.set_y_rot, current.yaw),
            (&MOJANG.entity.set_x_rot, current.pitch),
        ] {
            call_method(env, entity, member, &[JValue::Float(value)])?;
        }

        set_field_float(env, entity, &MOJANG.entity.y_rot_o, previous.yaw)?;
        set_field_float(env, entity, &MOJANG.entity.x_rot_o, previous.pitch)?;

        Ok(())
    }

    pub(super) fn entity_on_ground(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &MOJANG.entity.on_ground)?)
    }

    pub(super) fn entity_name(&self, env: &mut Env, entity: &JObject) -> Result<String, SdkError> {
        env.with_local_frame(4, |env| {
            let name = call_object(env, entity, &MOJANG.entity.get_name)?;
            let name = non_null(name, "Entity.getName")?;

            call_string(env, &name, &MOJANG.chat.get_string)?.ok_or(SdkError::UnexpectedNull {
                member: "Component.getString",
            })
        })
    }

    pub(super) fn entity_display_name(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<String, SdkError> {
        env.with_local_frame(4, |env| {
            let name = call_object(env, entity, &MOJANG.entity.get_display_name)?;

            if name.is_null() {
                return self.entity_name(env, entity);
            }

            call_string(env, &name, &MOJANG.chat.get_string)?.ok_or(SdkError::UnexpectedNull {
                member: "Component.getString",
            })
        })
    }

    pub(super) fn entity_type(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<EntityType, SdkError> {
        env.with_local_frame(4, |env| {
            let entity_type = call_object(env, entity, &MOJANG.entity.get_type)?;
            let entity_type = non_null(entity_type, "Entity.getType")?;
            let id = call_string(env, &entity_type, &MOJANG.entity.get_description_id)?;

            Ok(id
                .as_deref()
                .and_then(|id| id.strip_prefix("entity.minecraft."))
                .and_then(EntityType::from_id)
                .unwrap_or(EntityType::Unknown))
        })
    }

    pub(super) fn player_inherited_motion(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<Vec3, SdkError> {
        env.with_local_frame(4, |env| {
            let movement = call_object(env, player, &MOJANG.entity.get_known_movement)?;
            let motion = camera::vector(env, &movement)?;
            let on_ground = call_bool(env, player, &MOJANG.entity.on_ground)?;

            Ok(Vec3 {
                x: motion.x,
                y: if on_ground { 0.0 } else { motion.y },
                z: motion.z,
            })
        })
    }

    pub(super) fn entity_projectile(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Option<Projectile>, SdkError> {
        env.with_local_frame(8, |env| {
            let is_arrow = self.classes.is_instance(
                env,
                entity,
                "net.minecraft.world.entity.projectile.arrow.AbstractArrow",
            )?;
            let is_throwable = !is_arrow
                && self.classes.is_instance(
                    env,
                    entity,
                    "net.minecraft.world.entity.projectile.ThrowableProjectile",
                )?;

            let is_wind_charge = !is_arrow
                && !is_throwable
                && self.classes.is_instance(
                    env,
                    entity,
                    "net.minecraft.world.entity.projectile.hurtingprojectile.windcharge.AbstractWindCharge",
                )?;

            if !is_arrow && !is_throwable && !is_wind_charge {
                return Ok(None);
            }

            let grounded = call_bool(env, entity, &MOJANG.entity.on_ground)?
                || (is_arrow && call_bool(env, entity, &MOJANG.entity.arrow_is_in_ground)?);

            let kind = if is_arrow {
                ProjectileKind::Arrow
            } else if is_wind_charge {
                ProjectileKind::WindCharge
            } else if self.classes.is_instance(
                env,
                entity,
                "net.minecraft.world.entity.projectile.throwableitemprojectile.ThrownEnderpearl",
            )? {
                ProjectileKind::EnderPearl
            } else if self.classes.is_instance(
                env,
                entity,
                "net.minecraft.world.entity.projectile.throwableitemprojectile.AbstractThrownPotion",
            )? {
                ProjectileKind::Potion
            } else if self.classes.is_instance(
                env,
                entity,
                "net.minecraft.world.entity.projectile.throwableitemprojectile.ThrownExperienceBottle",
            )? {
                ProjectileKind::ExperienceBottle
            } else {
                ProjectileKind::Other
            };

            let shooter_id = if self.classes.is_instance(
                env,
                entity,
                "net.minecraft.world.entity.projectile.Projectile",
            )? {
                let owner = call_object(env, entity, &MOJANG.entity.projectile_get_owner)?;

                if owner.is_null() {
                    None
                } else {
                    Some(self.entity_id(env, &owner)?)
                }
            } else {
                None
            };

            Ok(Some(Projectile {
                kind,
                grounded,
                shooter_id,
            }))
        })
    }

    pub(super) fn player_unbobbed_eye_position(
        &self,
        env: &mut Env,
        player: &JObject,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError> {
        let base = self.entity_interpolated_position(env, player, partial_tick)?;
        let eye_height = self.entity_eye_height(env, player)?;

        let mut eye = Vec3 {
            y: base.y + f64::from(eye_height),
            ..base
        };

        env.with_local_frame(16, |env| {
            let minecraft = self.minecraft_local(env)?;
            let renderer = field_object(env, &minecraft, &MOJANG.client.game_renderer)?;
            let game_state = call_object(env, &renderer, &MOJANG.render.game_render_state)?;
            let options = field_object(env, &game_state, &MOJANG.render.options_render_state)?;

            if !field_bool(env, &options, &MOJANG.render.view_bobbing)? {
                return Ok(eye);
            }

            let level_state = field_object(env, &game_state, &MOJANG.render.level_render_state)?;
            let camera_state = field_object(env, &level_state, &MOJANG.render.camera_render_state)?;
            let pose_stack = self
                .classes
                .new_object(env, &MOJANG.render.new_pose_stack, &[])?;

            call_method(
                env,
                &renderer,
                &MOJANG.render.bob_view,
                &[JValue::Object(&camera_state), JValue::Object(&pose_stack)],
            )?;

            let last = call_object(env, &pose_stack, &MOJANG.render.last_pose)?;
            let pose = call_object(env, &last, &MOJANG.render.pose)?;
            let bob_matrix = self.classes.new_object(
                env,
                &MOJANG.render.copy_matrix,
                &[JValue::Object(&pose)],
            )?;
            let inverted = call_object(env, &bob_matrix, &MOJANG.render.invert_matrix)?;

            let cx = f64::from(call_float(
                env,
                &inverted,
                &Member::new("org.joml.Matrix4f", "m30", "()F"),
            )?);
            let cy = f64::from(call_float(
                env,
                &inverted,
                &Member::new("org.joml.Matrix4f", "m31", "()F"),
            )?);
            let cz = f64::from(call_float(
                env,
                &inverted,
                &Member::new("org.joml.Matrix4f", "m32", "()F"),
            )?);

            let camera = call_object(env, &renderer, &MOJANG.render.main_camera)?;
            let rotation = call_object(env, &camera, &MOJANG.render.camera_rotation)?;
            let qx = f64::from(call_float(
                env,
                &rotation,
                &Member::new("org.joml.Quaternionf", "x", "()F"),
            )?);
            let qy = f64::from(call_float(
                env,
                &rotation,
                &Member::new("org.joml.Quaternionf", "y", "()F"),
            )?);
            let qz = f64::from(call_float(
                env,
                &rotation,
                &Member::new("org.joml.Quaternionf", "z", "()F"),
            )?);
            let qw = f64::from(call_float(
                env,
                &rotation,
                &Member::new("org.joml.Quaternionf", "w", "()F"),
            )?);

            let tx = 2.0 * (qy * cz - qz * cy);
            let ty = 2.0 * (qz * cx - qx * cz);
            let tz = 2.0 * (qx * cy - qy * cx);

            eye.x += cx + qw * tx + (qy * tz - qz * ty);
            eye.y += cy + qw * ty + (qz * tx - qx * tz);
            eye.z += cz + qw * tz + (qx * ty - qy * tx);

            Ok(eye)
        })
    }

    pub(super) fn entity_projectile_item(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        env.with_local_frame(8, |env| {
            let stack = if self.classes.is_instance(
                env,
                entity,
                "net.minecraft.world.entity.projectile.ItemSupplier",
            )? {
                call_object(env, entity, &MOJANG.entity.item_supplier_get_item)?
            } else if self.classes.is_instance(
                env,
                entity,
                "net.minecraft.world.entity.projectile.arrow.AbstractArrow",
            )? {
                call_object(env, entity, &MOJANG.entity.arrow_pickup_item)?
            } else {
                return Ok(None);
            };

            if stack.is_null() || call_bool(env, &stack, &MOJANG.entity.item_stack_is_empty)? {
                return Ok(None);
            }

            let copy = call_object(env, &stack, &MOJANG.entity.item_stack_copy)?;

            Ok(Some(env.new_global_ref(copy)?))
        })
    }

    pub(super) fn living_health(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError> {
        Ok(call_float(env, entity, &MOJANG.entity.get_health)?)
    }

    pub(super) fn living_max_health(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<f32, SdkError> {
        Ok(call_float(env, entity, &MOJANG.entity.get_max_health)?)
    }

    pub(super) fn living_armor(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError> {
        Ok(call_method(env, entity, &MOJANG.entity.get_armor_value, &[])?.i()?)
    }
}
