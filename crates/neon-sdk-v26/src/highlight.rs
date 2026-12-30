use std::sync::atomic::{AtomicBool, Ordering};

use jni::{
    Env,
    objects::{JObject, JString},
};
use neon_jvm::{GameClasses, Member, Outcome, Value, call_method};
use neon_sdk::{GameVersion, SdkError, entity_highlight, has_entity_highlights};

use crate::mappings::MOJANG;

const GET_POST_CHAIN: Member = Member::new(
    "net.minecraft.client.renderer.ShaderManager",
    "getPostChain",
    "(Lnet/minecraft/resources/Identifier;Ljava/util/Set;)Lnet/minecraft/client/renderer/PostChain;",
);
const IDENTIFIER_GET_PATH: Member = Member::new(
    "net.minecraft.resources.Identifier",
    "getPath",
    "()Ljava/lang/String;",
);
const BLIT_ENTITY_OUTLINE: Member = Member::new(
    "net.minecraft.client.renderer.LevelRenderer",
    "blitEntityOutline",
    "()V",
);
const DO_ENTITY_OUTLINE: Member = Member::new(
    "net.minecraft.client.renderer.LevelRenderer",
    "doEntityOutline",
    "()V",
);

static INSTALLED: AtomicBool = AtomicBool::new(false);

pub(crate) fn install(
    env: &mut Env,
    classes: &GameClasses,
    version: GameVersion,
) -> Result<(), SdkError> {
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    let _ = neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.client.should_entity_appear_glowing,
        has_entity_highlights,
        move |env, invocation| {
            if !has_entity_highlights() {
                return Ok(Outcome::Proceed);
            }

            let Some(Value::Object(entity)) = invocation.arguments().first() else {
                return Ok(Outcome::Proceed);
            };

            if entity.is_null() {
                return Ok(Outcome::Proceed);
            }

            let id = call_method(env, entity, &MOJANG.entity.get_id, &[])?.i()?;
            if entity_highlight(id).is_some() {
                Ok(Outcome::Return(Value::Boolean(true)))
            } else {
                Ok(Outcome::Proceed)
            }
        },
    );

    let _ = neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.entity.get_team_color,
        has_entity_highlights,
        move |env, invocation| {
            if !has_entity_highlights() {
                return Ok(Outcome::Proceed);
            }

            let Some(entity) = invocation.receiver() else {
                return Ok(Outcome::Proceed);
            };

            let id = call_method(env, entity, &MOJANG.entity.get_id, &[])?.i()?;
            if let Some(color) = entity_highlight(id) {
                Ok(Outcome::Return(Value::Int((color & 0x00FF_FFFF) as i32)))
            } else {
                Ok(Outcome::Proceed)
            }
        },
    );

    let _ = neon_jvm::hook(env, classes, &GET_POST_CHAIN, move |env, invocation| {
        if !has_entity_highlights() {
            return Ok(Outcome::Proceed);
        }

        let Some(Value::Object(identifier)) = invocation.arguments().first() else {
            return Ok(Outcome::Proceed);
        };

        if identifier.is_null() {
            return Ok(Outcome::Proceed);
        }

        let path = call_method(env, identifier, &IDENTIFIER_GET_PATH, &[])?.l()?;

        if !path.is_null() && env.as_cast::<JString>(&path)?.try_to_string(env)? == "entity_outline"
        {
            return Ok(Outcome::Return(Value::Object(JObject::null())));
        }

        Ok(Outcome::Proceed)
    });

    let blit_outline = match version {
        GameVersion::V26_2 => &DO_ENTITY_OUTLINE,
        _ => &BLIT_ENTITY_OUTLINE,
    };
    let _ = neon_jvm::hook(env, classes, blit_outline, move |_env, _inv| {
        if has_entity_highlights() {
            Ok(Outcome::Cancel)
        } else {
            Ok(Outcome::Proceed)
        }
    });

    Ok(())
}
