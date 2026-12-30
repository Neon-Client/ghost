use jni::Env;
use neon_sdk::Minecraft;
pub use neon_world_render::{HighlightConfig, Scene};
pub(super) use neon_world_render::{HighlightRenderer, View, WorldRenderer};

use crate::{
    feature::{self, WorldFrame, visual::esp},
    render::RenderError,
};

pub(super) struct World {
    pub view: View,
    pub scene: Scene,
    pub highlight: HighlightConfig,
}

pub(super) fn collect(env: &mut Env) -> Result<Option<World>, RenderError> {
    if !feature::any_enabled() {
        return Ok(None);
    }

    let minecraft = Minecraft::get(env)?;

    let Some(level) = minecraft.level(env)? else {
        return Ok(None);
    };

    let Some(local) = minecraft.player(env)? else {
        return Ok(None);
    };

    let frame = WorldFrame {
        camera: minecraft.camera(env)?,
        level,
        local,
    };

    let mut scene = Scene::default();

    feature::render_world(env, &frame, &mut scene);

    Ok(Some(World {
        view: View {
            origin: [
                frame.camera.position.x,
                frame.camera.position.y,
                frame.camera.position.z,
            ],
            view_projection: frame.camera.view_projection,
        },
        scene,
        highlight: esp::highlight_config(),
    }))
}
