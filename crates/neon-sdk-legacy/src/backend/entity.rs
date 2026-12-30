use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    call_bool, call_float, call_method, call_object, call_string, field_bool, field_double,
    field_float, field_int, field_object, set_field_double, set_field_float, set_field_int,
};
use neon_sdk::{
    Aabb, EntityType, GameVersion, Handle, HurtTime, Interpolation, Movement, Projectile,
    ProjectileKind, Rotation, SdkError, Size, Vec3,
};

use super::LegacyBackend;
use crate::{entity_type::from_entity_string, movement};

impl LegacyBackend {
    pub(super) fn local_player(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        self.optional_field(env, minecraft, &self.mappings.the_player)
    }

    pub(super) fn entity_id(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError> {
        Ok(call_method(env, entity, &self.mappings.get_entity_id, &[])?.i()?)
    }

    pub(super) fn entity_server_position(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Vec3, SdkError> {
        let fixed = |value: i32| f64::from(value) / 32.0;

        Ok(Vec3 {
            x: fixed(field_int(env, entity, &self.mappings.server_pos_x)?),
            y: fixed(field_int(env, entity, &self.mappings.server_pos_y)?),
            z: fixed(field_int(env, entity, &self.mappings.server_pos_z)?),
        })
    }

    pub(super) fn entity_is_alive(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &self.mappings.is_entity_alive)?)
    }

    pub(super) fn entity_is_living(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(self
            .classes
            .is_instance(env, entity, self.mappings.living_class)?)
    }

    pub(super) fn entity_is_local_authoritative(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let minecraft = self.minecraft_local(env)?;
            let player = field_object(env, &minecraft, &self.mappings.the_player)?;

            if player.is_null() {
                return Ok(false);
            }

            if env
                .is_same_object(entity, &player)
                .map_err(neon_jvm::JvmError::from)?
            {
                return Ok(true);
            }

            let riding = field_object(env, &player, &self.mappings.riding_entity)?;

            if riding.is_null() {
                return Ok(false);
            }

            Ok(env
                .is_same_object(entity, &riding)
                .map_err(neon_jvm::JvmError::from)?)
        })
    }

    pub(super) fn entity_is_spectator(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        let Some(is_spectator) = &self.mappings.is_spectator else {
            return Ok(false);
        };

        if !self
            .classes
            .is_instance(env, entity, self.mappings.player_class)?
        {
            return Ok(false);
        }

        Ok(call_bool(env, entity, is_spectator)?)
    }

    pub(super) fn player_is_using_item(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, player, &self.mappings.is_using_item)?)
    }

    pub(super) fn entity_is_invisible(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &self.mappings.is_invisible)?)
    }

    pub(super) fn entity_is_teammate(
        &self,
        env: &mut Env,
        entity: &JObject,
        other: &JObject,
    ) -> Result<bool, SdkError> {
        let living = self.mappings.living_class;

        if !self.classes.is_instance(env, entity, living)?
            || !self.classes.is_instance(env, other, living)?
        {
            return Ok(false);
        }

        Ok(call_method(
            env,
            entity,
            &self.mappings.is_on_same_team,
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
            remaining: field_int(env, entity, &self.mappings.hurt_time)?,
            duration: field_int(env, entity, &self.mappings.max_hurt_time)?,
        })
    }

    pub(super) fn player_is_moving(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let input = field_object(env, player, &self.mappings.movement_input)?;

            if input.is_null() {
                return Ok(false);
            }

            Ok(
                field_float(env, &input, &self.mappings.move_forward)? != 0.0
                    || field_float(env, &input, &self.mappings.move_strafe)? != 0.0,
            )
        })
    }

    pub(super) fn player_movement(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<Option<Movement>, SdkError> {
        movement::movement(env, &self.classes, self.mappings, player)
    }

    pub(super) fn player_was_sprinting(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(field_bool(env, player, &self.mappings.server_sprint_state)?)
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
            &self.mappings.jump_ticks,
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
            let queue = field_object(env, player, &self.mappings.send_queue)?;

            if queue.is_null() {
                return Ok(());
            }

            let attack_action = self
                .classes
                .static_field(env, &self.mappings.use_entity_attack)?
                .l()?;
            let attack_packet = self.classes.new_object(
                env,
                &self.mappings.new_use_entity,
                &[JValue::Object(target), JValue::Object(&attack_action)],
            )?;
            let swing_packet = self.new_swing_packet(env, player)?;

            call_method(
                env,
                &queue,
                &self.mappings.add_to_send_queue,
                &[JValue::Object(&attack_packet)],
            )?;
            call_method(
                env,
                &queue,
                &self.mappings.add_to_send_queue,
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
            let queue = field_object(env, player, &self.mappings.send_queue)?;

            if queue.is_null() {
                return Ok(());
            }

            let swing_packet = self.new_swing_packet(env, player)?;

            call_method(
                env,
                &queue,
                &self.mappings.add_to_send_queue,
                &[JValue::Object(&swing_packet)],
            )?;

            Ok(())
        })
    }

    fn new_swing_packet<'local>(
        &self,
        env: &mut Env<'local>,
        player: &JObject,
    ) -> Result<JObject<'local>, neon_jvm::JvmError> {
        if self.mappings.new_animation.descriptor == "()V" {
            self.classes
                .new_object(env, &self.mappings.new_animation, &[])
        } else {
            self.classes.new_object(
                env,
                &self.mappings.new_animation,
                &[JValue::Object(player), JValue::Int(1)],
            )
        }
    }

    pub(super) fn entity_bounding_box(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Aabb, SdkError> {
        env.with_local_frame(4, |env| {
            let bounds = movement::entity_bounds(env, self.mappings, entity)?;

            movement::aabb(env, self.mappings, &bounds)
        })
    }

    pub(super) fn entity_velocity(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Vec3, SdkError> {
        Ok(Vec3 {
            x: field_double(env, entity, &self.mappings.motion_x)?,
            y: field_double(env, entity, &self.mappings.motion_y)?,
            z: field_double(env, entity, &self.mappings.motion_z)?,
        })
    }

    pub(super) fn entity_set_velocity(
        &self,
        env: &mut Env,
        entity: &JObject,
        velocity: Vec3,
    ) -> Result<(), SdkError> {
        set_field_double(env, entity, &self.mappings.motion_x, velocity.x)?;
        set_field_double(env, entity, &self.mappings.motion_y, velocity.y)?;
        set_field_double(env, entity, &self.mappings.motion_z, velocity.z)?;

        Ok(())
    }

    pub(super) fn entity_eye_height(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<f32, SdkError> {
        if self.mappings.y_offset.is_some()
            && self
                .classes
                .is_instance(env, entity, self.mappings.player_class)?
        {
            return Ok(if call_bool(env, entity, &self.mappings.is_sneaking)? {
                1.54
            } else {
                1.62
            });
        }

        Ok(call_float(env, entity, &self.mappings.get_eye_height)?)
    }

    pub(super) fn entity_is_sprinting(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &self.mappings.is_sprinting)?)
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
            &self.mappings.set_sprinting,
            &[JValue::Bool(sprinting)],
        )?;

        Ok(())
    }

    pub(super) fn entity_ticks_existed(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<i32, SdkError> {
        Ok(field_int(env, entity, &self.mappings.ticks_existed)?)
    }

    pub(super) fn entity_is_on_fire(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &self.mappings.is_burning)?)
    }

    pub(super) fn entity_is_in_liquid(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, entity, &self.mappings.is_in_water)?
            || call_bool(env, entity, &self.mappings.is_in_lava)?)
    }

    pub(super) fn entity_is_on_climbable(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        if !self
            .classes
            .is_instance(env, entity, self.mappings.living_class)?
        {
            return Ok(false);
        }

        Ok(call_bool(env, entity, &self.mappings.is_on_ladder)?)
    }

    pub(super) fn entity_previous_position(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Vec3, SdkError> {
        let y_offset = self.entity_y_offset(env, entity)?;

        Ok(Vec3 {
            x: field_double(env, entity, &self.mappings.last_tick_pos_x)?,
            y: field_double(env, entity, &self.mappings.last_tick_pos_y)? - y_offset,
            z: field_double(env, entity, &self.mappings.last_tick_pos_z)?,
        })
    }

    pub(super) fn entity_interpolation(
        &self,
        env: &mut Env,
        entity: &JObject,
        _ticks: usize,
    ) -> Result<Interpolation, SdkError> {
        movement::interpolation(env, &self.classes, self.mappings, entity)
    }

    pub(super) fn entity_is_remote_player(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(self
            .classes
            .is_instance(env, entity, self.mappings.other_player_class)?)
    }

    pub(super) fn entity_position(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Vec3, SdkError> {
        let y_offset = self.entity_y_offset(env, entity)?;

        Ok(Vec3 {
            x: field_double(env, entity, &self.mappings.pos_x)?,
            y: field_double(env, entity, &self.mappings.pos_y)? - y_offset,
            z: field_double(env, entity, &self.mappings.pos_z)?,
        })
    }

    fn entity_y_offset(&self, env: &mut Env, entity: &JObject) -> Result<f64, SdkError> {
        match &self.mappings.y_offset {
            Some(member) => Ok(f64::from(field_float(env, entity, member)?)),
            None => Ok(0.0),
        }
    }

    pub(super) fn entity_interpolated_position(
        &self,
        env: &mut Env,
        entity: &JObject,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError> {
        let current = self.entity_position(env, entity)?;
        let previous = self.entity_previous_position(env, entity)?;
        let blend = |from: f64, to: f64| from + (to - from) * f64::from(partial_tick);

        Ok(Vec3 {
            x: blend(previous.x, current.x),
            y: blend(previous.y, current.y),
            z: blend(previous.z, current.z),
        })
    }

    pub(super) fn entity_size(&self, env: &mut Env, entity: &JObject) -> Result<Size, SdkError> {
        Ok(Size {
            width: field_float(env, entity, &self.mappings.width)?,
            height: field_float(env, entity, &self.mappings.height)?,
        })
    }

    pub(super) fn entity_rotation(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Rotation, SdkError> {
        Ok(Rotation {
            yaw: field_float(env, entity, &self.mappings.rotation_yaw)?,
            pitch: field_float(env, entity, &self.mappings.rotation_pitch)?,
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
            yaw: field_float(env, entity, &self.mappings.prev_rotation_yaw)?,
            pitch: field_float(env, entity, &self.mappings.prev_rotation_pitch)?,
        });

        for (member, value) in [
            (&self.mappings.rotation_yaw, current.yaw),
            (&self.mappings.rotation_pitch, current.pitch),
            (&self.mappings.prev_rotation_yaw, previous.yaw),
            (&self.mappings.prev_rotation_pitch, previous.pitch),
        ] {
            set_field_float(env, entity, member, value)?;
        }

        Ok(())
    }

    pub(super) fn entity_on_ground(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(field_bool(env, entity, &self.mappings.on_ground)?)
    }

    pub(super) fn entity_name(&self, env: &mut Env, entity: &JObject) -> Result<String, SdkError> {
        env.with_local_frame(4, |env| {
            call_string(env, entity, &self.mappings.get_name)?.ok_or(SdkError::UnexpectedNull {
                member: "Entity.getName",
            })
        })
    }

    pub(super) fn entity_display_name(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<String, SdkError> {
        env.with_local_frame(4, |env| {
            let component = call_object(env, entity, &self.mappings.get_display_name)?;

            if component.is_null() {
                return self.entity_name(env, entity);
            }

            call_string(env, &component, &self.mappings.get_formatted_text)?.ok_or(
                SdkError::UnexpectedNull {
                    member: "IChatComponent.getFormattedText",
                },
            )
        })
    }

    pub(super) fn entity_type(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<EntityType, SdkError> {
        if self
            .classes
            .is_instance(env, entity, self.mappings.player_class)?
        {
            return Ok(EntityType::Player);
        }

        env.with_local_frame(4, |env| {
            let class = env
                .get_object_class(entity)
                .map_err(neon_jvm::JvmError::from)?;

            {
                let cache = self.entity_types.read();

                for (cached, entity_type) in cache.iter() {
                    if env
                        .is_same_object(&class, cached)
                        .map_err(neon_jvm::JvmError::from)?
                    {
                        return Ok(*entity_type);
                    }
                }
            }

            let resolved =
                if self
                    .classes
                    .is_instance(env, entity, self.mappings.fish_hook_class)?
                {
                    EntityType::FishingBobber
                } else if self.classes.is_instance(
                    env,
                    entity,
                    self.mappings.lightning_bolt_class,
                )? {
                    EntityType::LightningBolt
                } else {
                    let name = self.classes.call_static_object(
                        env,
                        &self.mappings.get_entity_string,
                        &[JValue::Object(entity)],
                    )?;

                    if name.is_null() {
                        EntityType::Unknown
                    } else {
                        let name = neon_jvm::read_string(env, name)?;
                        from_entity_string(&name).unwrap_or(EntityType::Unknown)
                    }
                };

            let global = env
                .new_global_ref(&class)
                .map_err(neon_jvm::JvmError::from)?;

            self.entity_types.write().push((global, resolved));

            Ok(resolved)
        })
    }

    pub(super) fn player_knockback_strength(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<f32, SdkError> {
        let arguments: &[JValue] = match self.info.version {
            GameVersion::V1_7_10 => &[JValue::Object(player), JValue::Object(player)],
            _ => &[JValue::Object(player)],
        };

        let level = self
            .classes
            .call_static(env, &self.mappings.knockback_modifier, arguments)?
            .i()?;

        Ok(level as f32)
    }

    pub(super) fn entity_projectile(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Option<Projectile>, SdkError> {
        env.with_local_frame(8, |env| {
            let is_arrow = self
                .classes
                .is_instance(env, entity, self.mappings.arrow_class)?;
            let is_throwable = !is_arrow
                && self
                    .classes
                    .is_instance(env, entity, self.mappings.throwable_class)?;

            if !is_arrow && !is_throwable {
                return Ok(None);
            }

            let grounded = field_bool(env, entity, &self.mappings.on_ground)?
                || if is_arrow {
                    field_bool(env, entity, &self.mappings.arrow_in_ground)?
                } else {
                    field_bool(env, entity, &self.mappings.throwable_in_ground)?
                };

            let kind = if is_arrow {
                ProjectileKind::Arrow
            } else if self
                .classes
                .is_instance(env, entity, self.mappings.ender_pearl_class)?
            {
                ProjectileKind::EnderPearl
            } else if self
                .classes
                .is_instance(env, entity, self.mappings.potion_entity_class)?
            {
                ProjectileKind::Potion
            } else if self
                .classes
                .is_instance(env, entity, self.mappings.exp_bottle_class)?
            {
                ProjectileKind::ExperienceBottle
            } else {
                ProjectileKind::Other
            };

            let shooter = if is_arrow {
                field_object(env, entity, &self.mappings.arrow_shooting_entity)?
            } else {
                call_object(env, entity, &self.mappings.throwable_get_thrower)?
            };
            let shooter_id = if shooter.is_null() {
                None
            } else {
                Some(self.entity_id(env, &shooter)?)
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

        env.with_local_frame(8, |env| {
            let minecraft = self.minecraft_local(env)?;
            let settings = field_object(env, &minecraft, &self.mappings.game_settings)?;

            if !field_bool(env, &settings, &self.mappings.view_bobbing)? {
                return Ok(eye);
            }

            let dist = field_float(env, player, &self.mappings.distance_walked_modified)?;
            let prev_dist = field_float(env, player, &self.mappings.prev_distance_walked_modified)?;
            let cam_yaw = field_float(env, player, &self.mappings.camera_yaw)?;
            let prev_cam_yaw = field_float(env, player, &self.mappings.prev_camera_yaw)?;
            let cam_pitch = field_float(env, player, &self.mappings.camera_pitch)?;
            let prev_cam_pitch = field_float(env, player, &self.mappings.prev_camera_pitch)?;

            let yaw = field_float(env, player, &self.mappings.rotation_yaw)?;
            let prev_yaw = field_float(env, player, &self.mappings.prev_rotation_yaw)?;
            let pitch = field_float(env, player, &self.mappings.rotation_pitch)?;
            let prev_pitch = field_float(env, player, &self.mappings.prev_rotation_pitch)?;
            let third_person = field_int(env, &settings, &self.mappings.third_person_view)?;

            let f = dist - prev_dist;
            let f1 = f64::from(-(dist + f * partial_tick));
            let f2 = f64::from(prev_cam_yaw + (cam_yaw - prev_cam_yaw) * partial_tick);
            let f3 = f64::from(prev_cam_pitch + (cam_pitch - prev_cam_pitch) * partial_tick);

            let pi = std::f64::consts::PI;
            let tx = (f1 * pi).sin() * f2 * 0.5;
            let ty = -((f1 * pi).cos() * f2).abs();
            let rz = ((f1 * pi).sin() * f2 * 3.0).to_radians();
            let rx = (((f1 * pi - 0.2).cos() * f2).abs() * 5.0 + f3).to_radians();

            let x1 = -tx * rz.cos() - ty * rz.sin();
            let y1 = tx * rz.sin() - ty * rz.cos();
            let x2 = x1;
            let y2 = y1 * rx.cos();
            let z2 = -y1 * rx.sin();

            let mut interp_yaw = f64::from(prev_yaw + (yaw - prev_yaw) * partial_tick);
            let mut interp_pitch = f64::from(prev_pitch + (pitch - prev_pitch) * partial_tick);

            if third_person == 2 {
                interp_yaw += 180.0;
                interp_pitch = -interp_pitch;
            }

            let pitch_rad = interp_pitch.to_radians();
            let yaw_rad = -(interp_yaw + 180.0).to_radians();

            let x3 = x2;
            let y3 = y2 * pitch_rad.cos() + z2 * pitch_rad.sin();
            let z3 = -y2 * pitch_rad.sin() + z2 * pitch_rad.cos();

            eye.x += x3 * yaw_rad.cos() + z3 * yaw_rad.sin();
            eye.y += y3;
            eye.z += -x3 * yaw_rad.sin() + z3 * yaw_rad.cos();

            Ok(eye)
        })
    }

    pub(super) fn entity_projectile_item(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        env.with_local_frame(8, |env| {
            if self
                .classes
                .is_instance(env, entity, self.mappings.potion_entity_class)?
            {
                let stack = field_object(env, entity, &self.mappings.potion_damage)?;

                if !stack.is_null() {
                    return Ok(Some(env.new_global_ref(stack)?));
                }

                return Ok(None);
            }

            let item_field = if self
                .classes
                .is_instance(env, entity, self.mappings.arrow_class)?
            {
                &self.mappings.item_arrow
            } else if self
                .classes
                .is_instance(env, entity, self.mappings.ender_pearl_class)?
            {
                &self.mappings.item_ender_pearl
            } else if self
                .classes
                .is_instance(env, entity, self.mappings.exp_bottle_class)?
            {
                &self.mappings.item_experience_bottle
            } else if self
                .classes
                .is_instance(env, entity, self.mappings.snowball_class)?
            {
                &self.mappings.item_snowball
            } else if self
                .classes
                .is_instance(env, entity, self.mappings.egg_class)?
            {
                &self.mappings.item_egg
            } else {
                return Ok(None);
            };

            let item = self.classes.static_field(env, item_field)?.l()?;

            if item.is_null() {
                return Ok(None);
            }

            let stack = self.classes.new_object(
                env,
                &self.mappings.new_item_stack,
                &[JValue::Object(&item)],
            )?;

            Ok(Some(env.new_global_ref(stack)?))
        })
    }

    pub(super) fn living_health(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError> {
        Ok(call_float(env, entity, &self.mappings.get_health)?)
    }

    pub(super) fn living_max_health(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<f32, SdkError> {
        Ok(call_float(env, entity, &self.mappings.get_max_health)?)
    }

    pub(super) fn living_armor(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError> {
        Ok(call_method(env, entity, &self.mappings.get_total_armor_value, &[])?.i()?)
    }
}
