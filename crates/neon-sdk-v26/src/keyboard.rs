use jni::{Env, JValue, objects::JObject};
use neon_jvm::{GameClasses, JvmError, call_object};
use neon_sdk::GameVersion;

use crate::mappings::MOJANG;

pub(crate) fn key_type<'local>(
    env: &mut Env<'local>,
    classes: &GameClasses,
    version: GameVersion,
) -> Result<JObject<'local>, JvmError> {
    let member = match version {
        GameVersion::V26_2 => &MOJANG.client.keyboard_type_26_2,
        _ => &MOJANG.client.keyboard_type,
    };

    Ok(classes.static_field(env, member)?.l()?)
}

pub(crate) fn is_down(
    env: &mut Env,
    classes: &GameClasses,
    version: GameVersion,
    minecraft: &JObject,
    code: i32,
) -> Result<bool, JvmError> {
    if version != GameVersion::V26_2 {
        return Ok(classes
            .call_static(env, &MOJANG.client.is_key_down, &[JValue::Int(code)])?
            .z()?);
    }

    env.with_local_frame(4, |env| {
        let window = call_object(env, minecraft, &MOJANG.client.get_window)?;

        Ok(classes
            .call_static(
                env,
                &MOJANG.client.is_key_down_26_2,
                &[JValue::Object(&window), JValue::Int(code)],
            )?
            .z()?)
    })
}
