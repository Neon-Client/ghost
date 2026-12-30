use jni::{
    Env, JValue,
    objects::{JClass, JObject},
};
use neon_jvm::{
    GameClasses, call_bool, call_method, call_object, field_bool, field_byte, field_double,
    field_float, field_int, field_object, ints, set_field_float, set_field_int,
};
use neon_sdk::{InboundPacketKind, OutboundPacketKind, SdkError, Vec3};

use crate::mappings::Mappings;

pub(crate) fn inbound_kind(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    packet: &JObject,
) -> Result<InboundPacketKind, SdkError> {
    if classes.is_instance(env, packet, mappings.join_packet)? {
        return Ok(InboundPacketKind::Join);
    }

    if classes.is_instance(env, packet, mappings.position_packet)? {
        return Ok(InboundPacketKind::Setback);
    }

    if classes.is_instance(env, packet, mappings.respawn_packet)? {
        return Ok(InboundPacketKind::WorldChange);
    }

    if classes.is_instance(env, packet, mappings.transaction_packet)? {
        return Ok(InboundPacketKind::Ping);
    }

    for &passive in mappings.passive_packets {
        if classes.is_instance(env, packet, passive)? {
            return Ok(InboundPacketKind::Passive);
        }
    }

    if classes.is_instance(env, packet, mappings.velocity_packet)? {
        return Ok(InboundPacketKind::Velocity {
            entity: field_int(env, packet, &mappings.velocity_entity)?,
        });
    }

    if classes.is_instance(env, packet, mappings.explosion_packet)? {
        return Ok(InboundPacketKind::Explosion);
    }

    if classes.is_instance(env, packet, mappings.move_packet)? {
        return Ok(InboundPacketKind::Movement {
            entity: field_int(env, packet, &mappings.move_entity)?,
            teleport: false,
        });
    }

    if classes.is_instance(env, packet, mappings.teleport_packet)? {
        return Ok(InboundPacketKind::Movement {
            entity: field_int(env, packet, &mappings.teleport_entity)?,
            teleport: true,
        });
    }

    if classes.is_instance(env, packet, mappings.destroy_packet)? {
        return env.with_local_frame(4, |env| {
            let entities = field_object(env, packet, &mappings.destroyed_entities)?;

            Ok(InboundPacketKind::Removal {
                entities: ints(env, entities)?,
            })
        });
    }

    Ok(InboundPacketKind::Other)
}

pub(crate) fn position(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    packet: &JObject,
    base: Vec3,
) -> Result<Option<Vec3>, SdkError> {
    let fixed = |value: i32| f64::from(value) / 32.0;

    if classes.is_instance(env, packet, mappings.teleport_packet)? {
        return Ok(Some(Vec3 {
            x: fixed(field_int(env, packet, &mappings.teleport_x)?),
            y: fixed(field_int(env, packet, &mappings.teleport_y)?),
            z: fixed(field_int(env, packet, &mappings.teleport_z)?),
        }));
    }

    if !classes.is_instance(env, packet, mappings.rel_move_packet)?
        && !classes.is_instance(env, packet, mappings.look_move_packet)?
    {
        return Ok(None);
    }

    let moved = |env: &mut Env, base: f64, member| -> Result<f64, SdkError> {
        let delta = field_byte(env, packet, member)?;

        Ok(fixed((base * 32.0).round() as i32 + i32::from(delta)))
    };

    Ok(Some(Vec3 {
        x: moved(env, base.x, &mappings.move_x)?,
        y: moved(env, base.y, &mappings.move_y)?,
        z: moved(env, base.z, &mappings.move_z)?,
    }))
}

pub(crate) fn velocity(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    packet: &JObject,
) -> Result<Option<Vec3>, SdkError> {
    if classes.is_instance(env, packet, mappings.velocity_packet)? {
        return Ok(Some(Vec3 {
            x: f64::from(field_int(env, packet, &mappings.velocity_x)?) / 8000.0,
            y: f64::from(field_int(env, packet, &mappings.velocity_y)?) / 8000.0,
            z: f64::from(field_int(env, packet, &mappings.velocity_z)?) / 8000.0,
        }));
    }

    if classes.is_instance(env, packet, mappings.explosion_packet)? {
        return Ok(Some(Vec3 {
            x: f64::from(field_float(env, packet, &mappings.explosion_x)?),
            y: f64::from(field_float(env, packet, &mappings.explosion_y)?),
            z: f64::from(field_float(env, packet, &mappings.explosion_z)?),
        }));
    }

    Ok(None)
}

pub(crate) fn scale_velocity(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    packet: &JObject,
    horizontal: f64,
    vertical: f64,
) -> Result<bool, SdkError> {
    if classes.is_instance(env, packet, mappings.velocity_packet)? {
        let x = field_int(env, packet, &mappings.velocity_x)?;
        let y = field_int(env, packet, &mappings.velocity_y)?;
        let z = field_int(env, packet, &mappings.velocity_z)?;

        set_field_int(
            env,
            packet,
            &mappings.velocity_x,
            (f64::from(x) * horizontal) as i32,
        )?;
        set_field_int(
            env,
            packet,
            &mappings.velocity_y,
            (f64::from(y) * vertical) as i32,
        )?;
        set_field_int(
            env,
            packet,
            &mappings.velocity_z,
            (f64::from(z) * horizontal) as i32,
        )?;

        return Ok(true);
    }

    if classes.is_instance(env, packet, mappings.explosion_packet)? {
        let x = field_float(env, packet, &mappings.explosion_x)?;
        let y = field_float(env, packet, &mappings.explosion_y)?;
        let z = field_float(env, packet, &mappings.explosion_z)?;

        set_field_float(
            env,
            packet,
            &mappings.explosion_x,
            (f64::from(x) * horizontal) as f32,
        )?;
        set_field_float(
            env,
            packet,
            &mappings.explosion_y,
            (f64::from(y) * vertical) as f32,
        )?;
        set_field_float(
            env,
            packet,
            &mappings.explosion_z,
            (f64::from(z) * horizontal) as f32,
        )?;

        return Ok(true);
    }

    Ok(false)
}

pub(crate) fn outbound_kind(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    packet: &JObject,
) -> Result<OutboundPacketKind, SdkError> {
    if classes.is_instance(env, packet, mappings.player_packet)? {
        if !field_bool(env, packet, &mappings.player_packet_moving)? {
            return Ok(OutboundPacketKind::PlayerMove { position: None });
        }

        return Ok(OutboundPacketKind::PlayerMove {
            position: Some(Vec3 {
                x: field_double(env, packet, &mappings.player_packet_x)?,
                y: field_double(env, packet, &mappings.player_packet_y)?,
                z: field_double(env, packet, &mappings.player_packet_z)?,
            }),
        });
    }

    if classes.is_instance(env, packet, mappings.player_action_packet)? {
        return Ok(OutboundPacketKind::EntityAction);
    }

    if classes.is_instance(env, packet, mappings.player_digging_packet)? {
        return Ok(OutboundPacketKind::Digging);
    }

    if classes.is_instance(env, packet, mappings.use_item_packet)? {
        return Ok(OutboundPacketKind::UseItem);
    }

    Ok(OutboundPacketKind::Other)
}

pub(crate) fn process(
    env: &mut Env,
    mappings: &Mappings,
    connection: &JObject,
    packet: &JObject,
) -> Result<(), SdkError> {
    if !call_bool(env, connection, &mappings.is_channel_open)? {
        return Ok(());
    }

    env.with_local_frame(4, |env| {
        let handler = call_object(env, connection, &mappings.connection_handler)?;

        if handler.is_null() {
            return Ok(());
        }

        call_method(
            env,
            packet,
            &mappings.process_packet,
            &[JValue::Object(&handler)],
        )?;

        Ok(())
    })
}

pub(crate) fn send(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &Mappings,
    connection: &JObject,
    packet: &JObject,
) -> Result<(), SdkError> {
    if !call_bool(env, connection, &mappings.is_channel_open)? {
        return Ok(());
    }

    if mappings.send_packet.descriptor.contains('[') {
        return env.with_local_frame(4, |env| {
            let listener_class =
                classes.class(env, "io.netty.util.concurrent.GenericFutureListener")?;
            let listener_class: &JClass = &listener_class;
            let listeners = env
                .new_object_array(0, listener_class, JObject::null())
                .map_err(neon_jvm::JvmError::from)?;

            call_method(
                env,
                connection,
                &mappings.send_packet,
                &[JValue::Object(packet), JValue::Object(&listeners)],
            )?;

            Ok(())
        });
    }

    call_method(
        env,
        connection,
        &mappings.send_packet,
        &[JValue::Object(packet)],
    )?;

    Ok(())
}
