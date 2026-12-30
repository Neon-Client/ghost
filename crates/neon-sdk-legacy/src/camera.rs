use std::sync::OnceLock;

use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    GameClasses, Member, call_method, call_object, field_double, field_float, field_int,
    field_object,
};
use neon_sdk::{Camera, SdkError, Vec3};

use crate::mappings::Mappings;

const GL_MODELVIEW_MATRIX: u32 = 0x0BA6;
const GL_PROJECTION_MATRIX: u32 = 0x0BA7;

type GlGetFloatv = unsafe extern "system" fn(u32, *mut f32);

static GL_GET_FLOATV: OnceLock<Option<GlGetFloatv>> = OnceLock::new();

pub(crate) fn camera(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    minecraft: &JObject,
) -> Result<Camera, SdkError> {
    env.with_local_frame(16, |env| {
        let render_manager = if mappings.render_manager.descriptor.starts_with('(') {
            call_object(env, minecraft, &mappings.render_manager)?
        } else {
            classes.static_field(env, &mappings.render_manager)?.l()?
        };
        let timer = field_object(env, minecraft, &mappings.timer)?;
        let (model_view, projection) = gl_matrices(env, classes, mappings)?;
        let settings = field_object(env, minecraft, &mappings.game_settings)?;
        let third_person = field_int(env, &settings, &mappings.third_person_view)? != 0;

        Ok(Camera {
            position: Vec3 {
                x: field_double(env, &render_manager, &mappings.viewer_pos_x)?,
                y: field_double(env, &render_manager, &mappings.viewer_pos_y)?,
                z: field_double(env, &render_manager, &mappings.viewer_pos_z)?,
            },
            view_projection: multiply(&projection, &model_view),
            partial_tick: field_float(env, &timer, &mappings.render_partial_ticks)?,
            third_person,
        })
    })
}

fn gl_matrices(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
) -> Result<([f32; 16], [f32; 16]), SdkError> {
    let get_floatv = *GL_GET_FLOATV.get_or_init(|| resolve_gl_get_floatv(env, classes));

    if let Some(gl_get_floatv) = get_floatv {
        let mut model_view = [0.0f32; 16];
        let mut projection = [0.0f32; 16];

        unsafe {
            gl_get_floatv(GL_MODELVIEW_MATRIX, model_view.as_mut_ptr());
            gl_get_floatv(GL_PROJECTION_MATRIX, projection.as_mut_ptr());
        }

        if projection.iter().any(|&v| v != 0.0) {
            return Ok((model_view, projection));
        }
    }

    Ok((
        matrix(env, classes, &mappings.model_view)?,
        matrix(env, classes, &mappings.projection)?,
    ))
}

fn resolve_gl_get_floatv(env: &mut Env, classes: &GameClasses) -> Option<GlGetFloatv> {
    const GET_ADDRESS: Member = Member::new(
        "org.lwjgl.opengl.GLContext",
        "getFunctionAddress",
        "(Ljava/lang/String;)J",
    );

    let name = env.new_string("glGetFloatv").ok()?;
    let address = classes
        .call_static(env, &GET_ADDRESS, &[JValue::Object(&name)])
        .ok()?
        .j()
        .ok()?;

    if address == 0 {
        return None;
    }

    Some(unsafe { std::mem::transmute::<usize, GlGetFloatv>(address as usize) })
}

fn matrix(env: &mut Env, classes: &GameClasses, field: &Member) -> Result<[f32; 16], SdkError> {
    const GET: Member = Member::new("java.nio.FloatBuffer", "get", "(I)F");

    let buffer = classes.static_field(env, field)?.l()?;
    let mut matrix = [0.0; 16];

    for (index, element) in matrix.iter_mut().enumerate() {
        *element = call_method(env, &buffer, &GET, &[JValue::Int(index as i32)])?.f()?;
    }

    Ok(matrix)
}

fn multiply(left: &[f32; 16], right: &[f32; 16]) -> [f32; 16] {
    std::array::from_fn(|index| {
        let (column, row) = (index / 4, index % 4);

        (0..4)
            .map(|inner| left[inner * 4 + row] * right[column * 4 + inner])
            .sum()
    })
}
