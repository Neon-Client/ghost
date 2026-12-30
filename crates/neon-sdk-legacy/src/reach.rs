use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    DetourError, GameClasses, Member, call_bool, call_float, call_method, call_object, elements,
    field_double, field_object, set_field_object,
};
use neon_sdk::{Handle, SdkError, Vec3};

use crate::{mappings::Mappings, movement};

struct Hit {
    entity: Handle,
    distance: f64,
}

pub(crate) fn pick(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    renderer: &JObject,
    partial_tick: f32,
    reach: &dyn Fn(&mut Env, f64) -> Result<f64, DetourError>,
) -> Result<(), DetourError> {
    env.with_local_frame(32, |env| {
        let minecraft = classes.call_static_object(env, &mappings.get_minecraft, &[])?;
        let viewer = if mappings.render_view_entity.descriptor.starts_with('(') {
            call_object(env, &minecraft, &mappings.render_view_entity)?
        } else {
            field_object(env, &minecraft, &mappings.render_view_entity)?
        };
        let world = field_object(env, &minecraft, &mappings.the_world)?;

        if viewer.is_null() || world.is_null() {
            return Ok(());
        }

        let controller = field_object(env, &minecraft, &mappings.player_controller)?;
        let vanilla = if call_bool(env, &controller, &mappings.extended_reach)? {
            6.0
        } else {
            3.0
        };
        let distance = reach(env, vanilla)?;

        if distance == vanilla {
            return Ok(());
        }

        let block_reach = f64::from(call_float(
            env,
            &controller,
            &mappings.block_reach_distance,
        )?);
        let block_hit = call_method(
            env,
            &viewer,
            &mappings.ray_trace,
            &[JValue::Double(block_reach), JValue::Float(partial_tick)],
        )?
        .l()?;
        let eyes = call_method(
            env,
            &viewer,
            &mappings.get_position_eyes,
            &[JValue::Float(partial_tick)],
        )?
        .l()?;
        let eyes = vector(env, mappings, &eyes)?;
        let look = call_method(
            env,
            &viewer,
            &mappings.get_look,
            &[JValue::Float(partial_tick)],
        )?
        .l()?;
        let look = vector(env, mappings, &look)?;

        let end = Vec3 {
            x: eyes.x + look.x * distance,
            y: eyes.y + look.y * distance,
            z: eyes.z + look.z * distance,
        };

        let block_distance = if !is_block(env, mappings, &block_hit)? {
            f64::INFINITY
        } else {
            let hit = field_object(env, &block_hit, &mappings.hit_vec)?;
            let hit = vector(env, mappings, &hit)?;

            ((hit.x - eyes.x).powi(2) + (hit.y - eyes.y).powi(2) + (hit.z - eyes.z).powi(2)).sqrt()
        };

        let search = movement::create_bounding_box(
            env,
            classes,
            mappings,
            &[
                JValue::Double(eyes.x.min(end.x) - 1.0),
                JValue::Double(eyes.y.min(end.y) - 1.0),
                JValue::Double(eyes.z.min(end.z) - 1.0),
                JValue::Double(eyes.x.max(end.x) + 1.0),
                JValue::Double(eyes.y.max(end.y) + 1.0),
                JValue::Double(eyes.z.max(end.z) + 1.0),
            ],
        )?;
        let candidates = call_method(
            env,
            &world,
            &mappings.entities_excluding,
            &[JValue::Object(&viewer), JValue::Object(&search)],
        )?
        .l()?;
        let riding = field_object(env, &viewer, &mappings.riding_entity)?;
        let mut nearest: Option<Hit> = None;

        for candidate in elements(env, &candidates)? {
            if env.is_same_object(&candidate, &riding)? {
                continue;
            }

            let Some((min, max)) = bounds(env, mappings, &candidate)? else {
                continue;
            };

            let Some(along) = intercept(eyes, end, min, max) else {
                continue;
            };
            let hit_distance = along * distance;

            if hit_distance < block_distance
                && nearest
                    .as_ref()
                    .is_none_or(|nearest| hit_distance < nearest.distance)
            {
                nearest = Some(Hit {
                    entity: candidate,
                    distance: hit_distance,
                });
            }
        }

        let null = JObject::null();

        let Some(hit) = nearest else {
            set_field_object(env, &minecraft, &mappings.object_mouse_over, &block_hit)?;
            set_field_object(env, &minecraft, &mappings.pointed_entity, &null)?;
            set_field_object(env, renderer, &mappings.renderer_pointed_entity, &null)?;

            return Ok(());
        };

        let hit_vec = movement::create_vec(
            env,
            classes,
            mappings,
            &[
                JValue::Double(eyes.x + look.x * hit.distance),
                JValue::Double(eyes.y + look.y * hit.distance),
                JValue::Double(eyes.z + look.z * hit.distance),
            ],
        )?;
        let target = classes.new_object(
            env,
            &mappings.new_entity_hit,
            &[JValue::Object(&hit.entity), JValue::Object(&hit_vec)],
        )?;
        let attackable = classes.is_instance(env, &hit.entity, mappings.living_class)?
            || classes.is_instance(env, &hit.entity, mappings.item_frame_class)?;
        let pointed: &JObject = if attackable { &hit.entity } else { &null };

        set_field_object(env, &minecraft, &mappings.object_mouse_over, &target)?;
        set_field_object(env, &minecraft, &mappings.pointed_entity, pointed)?;
        set_field_object(
            env,
            renderer,
            &mappings.renderer_pointed_entity,
            &hit.entity,
        )?;

        Ok(())
    })
}

fn is_block(env: &mut Env, mappings: &Mappings, hit: &JObject) -> Result<bool, SdkError> {
    if hit.is_null() {
        return Ok(false);
    }

    let kind = field_object(env, hit, &mappings.type_of_hit)?;
    let ordinal = call_method(
        env,
        &kind,
        &Member::new("java.lang.Enum", "ordinal", "()I"),
        &[],
    )?;

    Ok(ordinal.i()? == 1)
}

fn vector(env: &mut Env, mappings: &Mappings, vector: &JObject) -> Result<Vec3, SdkError> {
    Ok(Vec3 {
        x: field_double(env, vector, &mappings.vec_x)?,
        y: field_double(env, vector, &mappings.vec_y)?,
        z: field_double(env, vector, &mappings.vec_z)?,
    })
}

fn bounds(
    env: &mut Env,
    mappings: &Mappings,
    entity: &JObject,
) -> Result<Option<(Vec3, Vec3)>, SdkError> {
    env.with_local_frame(4, |env| {
        if !call_bool(env, entity, &mappings.can_be_collided_with)? {
            return Ok(None);
        }

        let border = f64::from(call_float(env, entity, &mappings.collision_border_size)?);
        let bounds = movement::entity_bounds(env, mappings, entity)?;

        let min = Vec3 {
            x: field_double(env, &bounds, &mappings.min_x)? - border,
            y: field_double(env, &bounds, &mappings.min_y)? - border,
            z: field_double(env, &bounds, &mappings.min_z)? - border,
        };
        let max = Vec3 {
            x: field_double(env, &bounds, &mappings.max_x)? + border,
            y: field_double(env, &bounds, &mappings.max_y)? + border,
            z: field_double(env, &bounds, &mappings.max_z)? + border,
        };

        Ok(Some((min, max)))
    })
}

fn intercept(from: Vec3, to: Vec3, min: Vec3, max: Vec3) -> Option<f64> {
    let mut near = 0.0_f64;
    let mut far = 1.0_f64;

    for (start, end, low, high) in [
        (from.x, to.x, min.x, max.x),
        (from.y, to.y, min.y, max.y),
        (from.z, to.z, min.z, max.z),
    ] {
        let delta = end - start;

        if delta == 0.0 {
            if start < low || start > high {
                return None;
            }

            continue;
        }

        let (entry, exit) = ((low - start) / delta, (high - start) / delta);

        near = near.max(entry.min(exit));
        far = far.min(entry.max(exit));

        if near > far {
            return None;
        }
    }

    Some(near)
}
