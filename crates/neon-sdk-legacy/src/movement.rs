use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    GameClasses, call_bool, call_float, call_method, call_object, elements, field_bool,
    field_double, field_float, field_int, field_object,
};
use neon_sdk::{Aabb, Interpolation, Movement, SdkError, Size, Vec3};

use crate::mappings::Mappings;

pub(crate) fn movement(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    player: &JObject,
) -> Result<Option<Movement>, SdkError> {
    env.with_local_frame(8, |env| {
        let riding = field_object(env, player, &mappings.riding_entity)?;
        let capabilities = field_object(env, player, &mappings.capabilities)?;

        if !riding.is_null()
            || call_bool(env, player, &mappings.is_in_water)?
            || call_bool(env, player, &mappings.is_in_lava)?
            || call_bool(env, player, &mappings.is_on_ladder)?
            || field_bool(env, &capabilities, &mappings.is_flying)?
        {
            return Ok(None);
        }

        let potion = classes.static_field(env, &mappings.jump_potion)?.l()?;
        let effect = call_method(
            env,
            player,
            &mappings.active_potion_effect,
            &[JValue::Object(&potion)],
        )?
        .l()?;
        let boost = if effect.is_null() {
            0.0
        } else {
            (call_method(env, &effect, &mappings.amplifier, &[])?.i()? + 1) as f32 * 0.1
        };
        let y_offset = match &mappings.y_offset {
            Some(member) => f64::from(field_float(env, player, member)?),
            None => 0.0,
        };
        let sneaking = call_bool(env, player, &mappings.is_sneaking)?;
        let eye_height = if mappings.y_offset.is_some() {
            if sneaking { 1.54 } else { 1.62 }
        } else {
            call_float(env, player, &mappings.get_eye_height)?
        };
        let jump_power = match &mappings.jump_upwards_motion {
            Some(member) => call_float(env, player, member)? + boost,
            None => 0.42 + boost,
        };

        Ok(Some(Movement {
            position: Vec3 {
                x: field_double(env, player, &mappings.pos_x)?,
                y: field_double(env, player, &mappings.pos_y)? - y_offset,
                z: field_double(env, player, &mappings.pos_z)?,
            },
            velocity: Vec3 {
                x: field_double(env, player, &mappings.motion_x)?,
                y: field_double(env, player, &mappings.motion_y)?,
                z: field_double(env, player, &mappings.motion_z)?,
            },
            size: Size {
                width: field_float(env, player, &mappings.width)?,
                height: field_float(env, player, &mappings.height)?,
            },
            eye_height,
            yaw: field_float(env, player, &mappings.rotation_yaw)?,
            forward: field_float(env, player, &mappings.living_forward)?,
            strafe: field_float(env, player, &mappings.living_strafing)?,
            speed: call_float(env, player, &mappings.ai_move_speed)?,
            jump_power,
            step_height: field_float(env, player, &mappings.step_height)?,
            jump_delay: field_int(env, player, &mappings.jump_ticks)?,
            on_ground: field_bool(env, player, &mappings.on_ground)?,
            sprinting: call_bool(env, player, &mappings.is_sprinting)?,
            sneaking,
            jumping: field_bool(env, player, &mappings.is_jumping)?,
        }))
    })
}

pub(crate) fn collisions(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    level: &JObject,
    entity: &JObject,
    area: Aabb,
) -> Result<Vec<Aabb>, SdkError> {
    env.with_local_frame(8, |env| {
        let args = [
            JValue::Double(area.min.x),
            JValue::Double(area.min.y),
            JValue::Double(area.min.z),
            JValue::Double(area.max.x),
            JValue::Double(area.max.y),
            JValue::Double(area.max.z),
        ];
        let area = create_bounding_box(env, classes, mappings, &args)?;
        let boxes = call_method(
            env,
            level,
            &mappings.colliding_boxes,
            &[JValue::Object(entity), JValue::Object(&area)],
        )?
        .l()?;

        elements(env, &boxes)?
            .iter()
            .map(|bounds| aabb(env, mappings, bounds))
            .collect()
    })
}

pub(crate) fn friction(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    level: &JObject,
    position: Vec3,
) -> Result<f32, SdkError> {
    env.with_local_frame(8, |env| {
        let block = if let (Some(new_pos), Some(get_state)) =
            (&mappings.new_block_pos, &mappings.get_block_state)
        {
            let below = classes.new_object(
                env,
                new_pos,
                &[
                    JValue::Double(position.x),
                    JValue::Double(position.y.floor() - 1.0),
                    JValue::Double(position.z),
                ],
            )?;
            let state = call_method(env, level, get_state, &[JValue::Object(&below)])?.l()?;

            call_object(env, &state, &mappings.get_block)?
        } else {
            call_method(
                env,
                level,
                &mappings.get_block,
                &[
                    JValue::Int(position.x.floor() as i32),
                    JValue::Int(position.y.floor() as i32 - 1),
                    JValue::Int(position.z.floor() as i32),
                ],
            )?
            .l()?
        };

        Ok(field_float(env, &block, &mappings.slipperiness)?)
    })
}

pub(crate) fn interpolation(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    entity: &JObject,
) -> Result<Interpolation, SdkError> {
    let [steps, x, y, z] = if classes.is_instance(env, entity, mappings.other_player_class)? {
        [
            &mappings.other_player_increments,
            &mappings.other_player_x,
            &mappings.other_player_y,
            &mappings.other_player_z,
        ]
    } else if classes.is_instance(env, entity, mappings.living_class)? {
        [
            &mappings.new_pos_increments,
            &mappings.new_pos_x,
            &mappings.new_pos_y,
            &mappings.new_pos_z,
        ]
    } else {
        return Ok(Interpolation::Idle);
    };

    let steps = field_int(env, entity, steps)?;

    if steps <= 0 {
        return Ok(Interpolation::Idle);
    }

    Ok(Interpolation::Linear {
        target: Vec3 {
            x: field_double(env, entity, x)?,
            y: field_double(env, entity, y)?,
            z: field_double(env, entity, z)?,
        },
        steps,
    })
}

pub(crate) fn aabb(env: &mut Env, mappings: &Mappings, bounds: &JObject) -> Result<Aabb, SdkError> {
    Ok(Aabb {
        min: Vec3 {
            x: field_double(env, bounds, &mappings.min_x)?,
            y: field_double(env, bounds, &mappings.min_y)?,
            z: field_double(env, bounds, &mappings.min_z)?,
        },
        max: Vec3 {
            x: field_double(env, bounds, &mappings.max_x)?,
            y: field_double(env, bounds, &mappings.max_y)?,
            z: field_double(env, bounds, &mappings.max_z)?,
        },
    })
}

pub(crate) fn create_bounding_box<'local>(
    env: &mut Env<'local>,
    classes: &GameClasses,
    mappings: &Mappings,
    args: &[JValue],
) -> Result<JObject<'local>, neon_jvm::JvmError> {
    if mappings.create_bounding_box.name == "<init>" {
        classes.new_object(env, &mappings.create_bounding_box, args)
    } else {
        classes.call_static_object(env, &mappings.create_bounding_box, args)
    }
}

pub(crate) fn create_vec<'local>(
    env: &mut Env<'local>,
    classes: &GameClasses,
    mappings: &Mappings,
    args: &[JValue],
) -> Result<JObject<'local>, neon_jvm::JvmError> {
    if mappings.create_vec.name == "<init>" {
        classes.new_object(env, &mappings.create_vec, args)
    } else {
        classes.call_static_object(env, &mappings.create_vec, args)
    }
}

pub(crate) fn entity_bounds<'local>(
    env: &mut Env<'local>,
    mappings: &Mappings,
    entity: &JObject,
) -> Result<JObject<'local>, neon_jvm::JvmError> {
    if mappings.entity_bounding_box.descriptor.starts_with('(') {
        call_object(env, entity, &mappings.entity_bounding_box)
    } else {
        field_object(env, entity, &mappings.entity_bounding_box)
    }
}
