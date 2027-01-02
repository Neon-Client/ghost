use jni::Env;
use neon_jvm::{GameClasses, JvmError};
use neon_sdk::{GameVersion, Loader, MappingFlavor};

use crate::mappings::{
    V1_7_10_CALAMUS, V1_7_10_MCP, V1_7_10_NOTCH, V1_7_10_SRG, V1_8_9_CALAMUS, V1_8_9_MCP,
    V1_8_9_NOTCH, V1_8_9_SRG,
};

pub fn probe(
    env: &mut Env,
    classes: &GameClasses,
) -> Result<Option<(GameVersion, MappingFlavor, Loader)>, JvmError> {
    let Some((version, flavor)) = detect(env, classes)? else {
        return Ok(None);
    };
    let forge = classes.exists(env, "net.minecraftforge.common.MinecraftForge")?;
    let loader = if forge {
        Loader::Forge
    } else if classes.exists(env, "net.fabricmc.loader.api.FabricLoader")? {
        Loader::Fabric
    } else {
        Loader::Vanilla
    };

    Ok(Some((version, flavor, loader)))
}

fn detect(
    env: &mut Env,
    classes: &GameClasses,
) -> Result<Option<(GameVersion, MappingFlavor)>, JvmError> {
    for (version, mappings, flavor) in [
        (GameVersion::V1_8_9, &V1_8_9_SRG, MappingFlavor::Srg),
        (GameVersion::V1_8_9, &V1_8_9_MCP, MappingFlavor::Mcp),
        (GameVersion::V1_8_9, &V1_8_9_CALAMUS, MappingFlavor::Calamus),
        (GameVersion::V1_8_9, &V1_8_9_NOTCH, MappingFlavor::Notch),
        (GameVersion::V1_7_10, &V1_7_10_SRG, MappingFlavor::Srg),
        (GameVersion::V1_7_10, &V1_7_10_MCP, MappingFlavor::Mcp),
        (
            GameVersion::V1_7_10,
            &V1_7_10_CALAMUS,
            MappingFlavor::Calamus,
        ),
        (
            GameVersion::V1_7_10,
            &V1_7_10_CALAMUS,
            MappingFlavor::Calamus,
        ),
        (GameVersion::V1_7_10, &V1_7_10_NOTCH, MappingFlavor::Notch),
    ] {
        if classes.has_static_method(env, &mappings.get_minecraft)?
            && classes.has_field(env, &mappings.the_player)?
        {
            return Ok(Some((version, flavor)));
        }
    }

    Ok(None)
}
