use std::collections::VecDeque;

use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    GameClasses, call_bool, call_double, call_float, call_method, call_object, elements,
    field_bool, field_double, field_float, field_int, field_object, set_field_float,
};
use neon_sdk::{Aabb, GameVersion, Interpolation, Movement, SdkError, Size, Vec3};

use crate::{camera, mappings::MOJANG};

pub(crate) fn movement(env: &mut Env, player: &JObject) -> Result<Option<Movement>, SdkError> {
    env.with_local_frame(8, |env| {
        let abilities = call_object(env, player, &MOJANG.entity.get_abilities)?;

        if call_bool(env, player, &MOJANG.entity.is_passenger)?
            || call_bool(env, player, &MOJANG.entity.is_in_water)?
            || call_bool(env, player, &MOJANG.entity.is_in_lava)?
            || call_bool(env, player, &MOJANG.entity.on_climbable)?
            || call_bool(env, player, &MOJANG.entity.is_fall_flying)?
            || field_bool(env, &abilities, &MOJANG.entity.flying)?
        {
            return Ok(None);
        }

        let velocity = call_object(env, player, &MOJANG.entity.delta_movement)?;

        Ok(Some(Movement {
            position: Vec3 {
                x: call_double(env, player, &MOJANG.entity.get_x)?,
                y: call_double(env, player, &MOJANG.entity.get_y)?,
                z: call_double(env, player, &MOJANG.entity.get_z)?,
            },
            velocity: camera::vector(env, &velocity)?,
            size: Size {
                width: call_float(env, player, &MOJANG.entity.get_bb_width)?,
                height: call_float(env, player, &MOJANG.entity.get_bb_height)?,
            },
            eye_height: call_float(env, player, &MOJANG.entity.get_eye_height)?,
            yaw: call_float(env, player, &MOJANG.entity.get_y_rot)?,
            forward: field_float(env, player, &MOJANG.entity.zza)?,
            strafe: field_float(env, player, &MOJANG.entity.xxa)?,
            speed: call_float(env, player, &MOJANG.entity.get_speed)?,
            jump_power: call_float(env, player, &MOJANG.entity.get_jump_power)?,
            step_height: call_float(env, player, &MOJANG.entity.max_up_step)?,
            jump_delay: field_int(env, player, &MOJANG.entity.no_jump_delay)?,
            on_ground: call_bool(env, player, &MOJANG.entity.on_ground)?,
            sprinting: call_bool(env, player, &MOJANG.entity.is_sprinting)?,
            sneaking: call_bool(env, player, &MOJANG.entity.is_shift_key_down)?,
            jumping: field_bool(env, player, &MOJANG.entity.jumping)?,
        }))
    })
}

pub(crate) fn collisions(
    env: &mut Env,
    classes: &GameClasses,
    level: &JObject,
    entity: &JObject,
    area: Aabb,
) -> Result<Vec<Aabb>, SdkError> {
    env.with_local_frame(8, |env| {
        let area = classes.new_object(
            env,
            &MOJANG.world.new_aabb,
            &[
                JValue::Double(area.min.x),
                JValue::Double(area.min.y),
                JValue::Double(area.min.z),
                JValue::Double(area.max.x),
                JValue::Double(area.max.y),
                JValue::Double(area.max.z),
            ],
        )?;
        let shapes = call_method(
            env,
            level,
            &MOJANG.world.block_collisions,
            &[JValue::Object(entity), JValue::Object(&area)],
        )?
        .l()?;
        let mut collisions = Vec::new();

        for shape in elements(env, &shapes)? {
            let boxes = env.with_local_frame(4, |env| {
                let boxes = call_object(env, &shape, &MOJANG.world.to_aabbs)?;

                Ok::<_, SdkError>(elements(env, &boxes)?)
            })?;

            for bounds in boxes {
                collisions.push(aabb(env, &bounds)?);
            }
        }

        Ok(collisions)
    })
}

pub(crate) fn friction(
    env: &mut Env,
    classes: &GameClasses,
    level: &JObject,
    position: Vec3,
) -> Result<f32, SdkError> {
    env.with_local_frame(8, |env| {
        let below = classes.call_static_object(
            env,
            &MOJANG.world.block_pos_containing,
            &[
                JValue::Double(position.x),
                JValue::Double(position.y - 0.500001),
                JValue::Double(position.z),
            ],
        )?;
        let state = call_method(
            env,
            level,
            &MOJANG.world.get_block_state,
            &[JValue::Object(&below)],
        )?
        .l()?;
        let block = call_object(env, &state, &MOJANG.world.get_block)?;

        Ok(call_float(env, &block, &MOJANG.world.get_friction)?)
    })
}

pub(crate) fn interpolation(
    env: &mut Env,
    classes: &GameClasses,
    version: GameVersion,
    entity: &JObject,
    ticks: usize,
) -> Result<Interpolation, SdkError> {
    env.with_local_frame(8, |env| {
        let handler = call_object(env, entity, &MOJANG.entity.get_interpolation)?;

        if handler.is_null() || !call_bool(env, &handler, &MOJANG.entity.has_active_interpolation)?
        {
            return Ok(Interpolation::Idle);
        }

        if version == GameVersion::V26_2 {
            let target = call_object(env, &handler, &MOJANG.entity.interpolation_position)?;
            let data = field_object(env, &handler, &MOJANG.entity.interpolation_data)?;

            return Ok(Interpolation::Linear {
                target: camera::vector(env, &target)?,
                steps: field_int(env, &data, &MOJANG.entity.interpolation_steps)?,
            });
        }

        let target = call_object(env, &handler, &MOJANG.entity.interpolation_target)?;

        if target.is_null() {
            return Ok(Interpolation::Unsupported);
        }

        let target = call_object(env, &target, &MOJANG.world.target_position)?;
        let target = camera::vector(env, &target)?;

        if classes.is_instance(
            env,
            &handler,
            "net.minecraft.world.entity.LinearInterpolationHandler",
        )? {
            let data = field_object(env, &handler, &MOJANG.entity.linear_data)?;

            return Ok(Interpolation::Linear {
                target,
                steps: field_int(env, &data, &MOJANG.entity.linear_remaining_steps)?,
            });
        }

        if classes.is_instance(
            env,
            &handler,
            "net.minecraft.world.entity.SteppedInterpolationHandler",
        )? {
            let positions = match version {
                GameVersion::V26_4 => stepped_positions_v26_4(env, entity, &handler, ticks)?,
                _ => stepped_positions_v26_3(env, classes, entity, &handler, ticks)?,
            };

            return Ok(Interpolation::Stepped { target, positions });
        }

        Ok(Interpolation::Unsupported)
    })
}

pub(crate) fn aabb(env: &mut Env, bounds: &JObject) -> Result<Aabb, SdkError> {
    Ok(Aabb {
        min: Vec3 {
            x: field_double(env, bounds, &MOJANG.world.min_x)?,
            y: field_double(env, bounds, &MOJANG.world.min_y)?,
            z: field_double(env, bounds, &MOJANG.world.min_z)?,
        },
        max: Vec3 {
            x: field_double(env, bounds, &MOJANG.world.max_x)?,
            y: field_double(env, bounds, &MOJANG.world.max_y)?,
            z: field_double(env, bounds, &MOJANG.world.max_z)?,
        },
    })
}

fn stepped_positions_v26_4(
    env: &mut Env,
    entity: &JObject,
    handler: &JObject,
    ticks: usize,
) -> Result<Vec<Vec3>, SdkError> {
    env.with_local_frame(16, |env| {
        let source = field_object(env, handler, &MOJANG.entity.stepped_data)?;
        let current_step = field_object(env, &source, &MOJANG.entity.stepped_current_step)?;
        let current_position = call_object(env, &current_step, &MOJANG.world.target_position)?;
        let mut current = camera::vector(env, &current_position)?;

        let mut remaining_ticks = field_float(env, &source, &MOJANG.entity.remaining_ticks)?;
        let mut total_weight = field_float(env, &source, &MOJANG.entity.stepped_total_weight)?;
        let source_steps = field_object(env, &source, &MOJANG.entity.stepped_remaining_steps_list)?;
        let mut steps = VecDeque::new();

        for step in elements(env, &source_steps)? {
            let (position, weight) = env.with_local_frame(4, |env| {
                let position = call_object(env, &step, &MOJANG.world.target_position)?;
                let position = camera::vector(env, &position)?;
                let weight = field_float(env, &step, &MOJANG.entity.stepped_step_weight)?;

                Ok::<_, SdkError>((position, weight))
            })?;

            steps.push_back((position, weight));
        }

        let level = call_object(env, entity, &MOJANG.entity.entity_level)?;
        let tick_speed = call_float(env, &level, &MOJANG.world.relative_tick_speed)?;
        let mut positions = Vec::with_capacity(ticks);

        for _ in 0..ticks {
            if remaining_ticks > 0.0 {
                let mut weight_to_consume = tick_speed * total_weight / remaining_ticks;

                total_weight -= weight_to_consume;
                remaining_ticks -= tick_speed;

                let mut advanced = false;

                while let Some((step_position, step_weight)) = steps.front_mut() {
                    let weight = *step_weight;

                    if weight_to_consume < weight {
                        let progress = weight_to_consume / weight;

                        if progress > 0.0 {
                            let t = f64::from(progress);

                            current = Vec3 {
                                x: current.x + (step_position.x - current.x) * t,
                                y: current.y + (step_position.y - current.y) * t,
                                z: current.z + (step_position.z - current.z) * t,
                            };
                        }

                        *step_weight -= weight_to_consume;
                        advanced = true;
                        break;
                    }

                    weight_to_consume -= weight;
                    current = *step_position;
                    steps.pop_front();
                }

                if !advanced {
                    steps.clear();
                    remaining_ticks = 0.0;
                    total_weight = 0.0;
                }
            }

            positions.push(current);
        }

        Ok(positions)
    })
}

fn stepped_positions_v26_3(
    env: &mut Env,
    classes: &GameClasses,
    entity: &JObject,
    handler: &JObject,
    ticks: usize,
) -> Result<Vec<Vec3>, SdkError> {
    env.with_local_frame(16, |env| {
        let source = field_object(env, handler, &MOJANG.entity.stepped_data)?;
        let snapshot = classes.new_object(env, &MOJANG.entity.new_stepped_data, &[])?;

        copy_target(env, &source, &snapshot)?;

        let source_last = field_object(env, &source, &MOJANG.entity.last_step)?;
        let snapshot_last = field_object(env, &snapshot, &MOJANG.entity.last_step)?;

        copy_target(env, &source_last, &snapshot_last)?;

        let source_steps = field_object(env, &source, &MOJANG.entity.remaining_steps)?;
        let snapshot_steps = field_object(env, &snapshot, &MOJANG.entity.remaining_steps)?;

        call_method(
            env,
            &snapshot_steps,
            &MOJANG.network.add_all,
            &[JValue::Object(&source_steps)],
        )?;

        for member in [
            &MOJANG.entity.current_step_ticks,
            &MOJANG.entity.remaining_ticks,
            &MOJANG.entity.interpolation_speed,
        ] {
            let value = field_float(env, &source, member)?;

            set_field_float(env, &snapshot, member, value)?;
        }

        let entity_type = call_object(env, entity, &MOJANG.entity.get_type)?;
        let interval = call_method(env, &entity_type, &MOJANG.entity.update_interval, &[])?.i()?;
        let level = call_object(env, entity, &MOJANG.entity.entity_level)?;
        let tick_speed = call_float(env, &level, &MOJANG.world.relative_tick_speed)?;
        let mut positions = Vec::with_capacity(ticks);

        for _ in 0..ticks {
            let position = env.with_local_frame(4, |env| {
                let next = call_object(env, &snapshot, &MOJANG.entity.next_stepped_position)?;
                let position = call_object(env, &next, &MOJANG.world.target_position)?;

                camera::vector(env, &position)
            })?;

            positions.push(position);

            call_method(
                env,
                &snapshot,
                &MOJANG.entity.advance_stepped,
                &[JValue::Float(tick_speed), JValue::Int(interval)],
            )?;
        }

        Ok(positions)
    })
}

fn copy_target(env: &mut Env, source: &JObject, destination: &JObject) -> Result<(), SdkError> {
    env.with_local_frame(4, |env| {
        let position = call_object(env, source, &MOJANG.world.target_position)?;
        let y_rot = call_float(env, source, &MOJANG.world.target_y_rot)?;
        let x_rot = call_float(env, source, &MOJANG.world.target_x_rot)?;

        call_method(
            env,
            destination,
            &MOJANG.world.set_target,
            &[
                JValue::Object(&position),
                JValue::Float(y_rot),
                JValue::Float(x_rot),
            ],
        )?;

        Ok(())
    })
}
