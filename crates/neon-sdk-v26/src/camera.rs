use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    GameClasses, Member, call_bool, call_float, call_method, call_object, field_bool, field_double,
    field_object,
};
use neon_sdk::{Camera, SdkError, Vec3};

use crate::mappings::MOJANG;

pub(crate) fn camera(
    env: &mut Env,
    classes: &GameClasses,
    minecraft: &JObject,
) -> Result<Camera, SdkError> {
    env.with_local_frame(24, |env| {
        let renderer = field_object(env, minecraft, &MOJANG.client.game_renderer)?;
        let camera = call_object(env, &renderer, &MOJANG.render.main_camera)?;
        let delta_tracker = call_object(env, minecraft, &MOJANG.client.get_delta_tracker)?;

        let partial_tick = call_method(
            env,
            &camera,
            &MOJANG.render.camera_partial_tick,
            &[JValue::Object(&delta_tracker)],
        )?
        .f()?;
        let third_person = call_bool(env, &camera, &MOJANG.render.camera_detached)?;

        let game_state = call_object(env, &renderer, &MOJANG.render.game_render_state)?;
        let level_state = field_object(env, &game_state, &MOJANG.render.level_render_state)?;
        let state = field_object(env, &level_state, &MOJANG.render.camera_render_state)?;
        let position = field_object(env, &state, &MOJANG.render.camera_position)?;

        let matrix = view_projection(env, classes, &renderer, &game_state, &state)?;
        let mut view_projection = [0.0; 16];

        for (element, name) in view_projection.iter_mut().zip([
            "m00", "m01", "m02", "m03", "m10", "m11", "m12", "m13", "m20", "m21", "m22", "m23",
            "m30", "m31", "m32", "m33",
        ]) {
            let member = Member::new("org.joml.Matrix4f", name, "()F");

            *element = call_float(env, &matrix, &member)?;
        }

        Ok(Camera {
            position: vector(env, &position)?,
            view_projection,
            partial_tick,
            third_person,
        })
    })
}

fn view_projection<'local>(
    env: &mut Env<'local>,
    classes: &GameClasses,
    renderer: &JObject,
    game_state: &JObject,
    state: &JObject,
) -> Result<JObject<'local>, SdkError> {
    let pose_stack = classes.new_object(env, &MOJANG.render.new_pose_stack, &[])?;
    let arguments = [JValue::Object(state), JValue::Object(&pose_stack)];
    let options = field_object(env, game_state, &MOJANG.render.options_render_state)?;

    call_method(env, renderer, &MOJANG.render.bob_hurt, &arguments)?;

    if field_bool(env, &options, &MOJANG.render.view_bobbing)? {
        call_method(env, renderer, &MOJANG.render.bob_view, &arguments)?;
    }

    let last = call_object(env, &pose_stack, &MOJANG.render.last_pose)?;
    let bobbing = call_object(env, &last, &MOJANG.render.pose)?;
    let projection = field_object(env, state, &MOJANG.render.projection_matrix)?;
    let view_rotation = field_object(env, state, &MOJANG.render.view_rotation_matrix)?;
    let matrix = classes.new_object(
        env,
        &MOJANG.render.copy_matrix,
        &[JValue::Object(&projection)],
    )?;

    for factor in [&bobbing, &view_rotation] {
        call_method(
            env,
            &matrix,
            &MOJANG.render.multiply_matrix,
            &[JValue::Object(factor)],
        )?;
    }

    Ok(matrix)
}

pub(crate) fn vector(env: &mut Env, vector: &JObject) -> Result<Vec3, SdkError> {
    Ok(Vec3 {
        x: field_double(env, vector, &MOJANG.world.vec_x)?,
        y: field_double(env, vector, &MOJANG.world.vec_y)?,
        z: field_double(env, vector, &MOJANG.world.vec_z)?,
    })
}
