use jni::Env;
use neon_jvm::{GameClasses, JvmError};
use neon_sdk::{GameVersion, Loader};

use crate::mappings::MOJANG;

pub fn probe(
    env: &mut Env,
    classes: &GameClasses,
) -> Result<Option<(GameVersion, Loader)>, JvmError> {
    if !classes.has_static_method(env, &MOJANG.client.get_instance)? {
        return Ok(None);
    }

    let version = if classes.exists(
        env,
        "net.minecraft.network.protocol.game.ClientboundAddEntityMotionPacket",
    )? {
        GameVersion::V26_4
    } else if classes.exists(env, "com.mojang.blaze3d.platform.SDLEventHandler")? {
        GameVersion::V26_3
    } else {
        GameVersion::V26_2
    };
    let loader = detect_loader(|name| classes.exists(env, name))?;

    Ok(Some((version, loader)))
}

fn detect_loader(
    mut exists: impl FnMut(&'static str) -> Result<bool, JvmError>,
) -> Result<Loader, JvmError> {
    if exists("net.fabricmc.loader.api.FabricLoader")? {
        return Ok(Loader::Fabric);
    }

    if exists("net.neoforged.fml.loading.FMLLoader")? {
        return Ok(Loader::NeoForge);
    }

    Ok(Loader::Vanilla)
}
