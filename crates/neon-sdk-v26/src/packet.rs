use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    GameClasses, call_bool, call_method, call_object, field_double, field_int, ints,
    set_field_double,
};
use neon_sdk::{GameVersion, InboundPacketKind, OutboundPacketKind, SdkError, Vec3};

use crate::{camera, mappings::MOJANG};

pub(crate) fn inbound_kind(
    env: &mut Env,
    classes: &GameClasses,
    version: GameVersion,
    packet: &JObject,
) -> Result<InboundPacketKind, SdkError> {
    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.game.ClientboundLoginPacket",
    )? {
        return Ok(InboundPacketKind::Join);
    }

    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.game.ClientboundPlayerPositionPacket",
    )? {
        return Ok(InboundPacketKind::Setback);
    }

    for world_change in [
        "net.minecraft.network.protocol.game.ClientboundRespawnPacket",
        "net.minecraft.network.protocol.game.ClientboundStartConfigurationPacket",
    ] {
        if classes.is_instance(env, packet, world_change)? {
            return Ok(InboundPacketKind::WorldChange);
        }
    }

    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.common.ClientboundPingPacket",
    )? {
        return Ok(InboundPacketKind::Ping);
    }

    for passive in [
        "net.minecraft.network.protocol.game.ClientboundSetTitleTextPacket",
        "net.minecraft.network.protocol.game.ClientboundSetTitlesAnimationPacket",
        "net.minecraft.network.protocol.game.ClientboundSetSubtitleTextPacket",
        "net.minecraft.network.protocol.game.ClientboundSoundPacket",
        "net.minecraft.network.protocol.game.ClientboundStopSoundPacket",
        "net.minecraft.network.protocol.game.ClientboundSystemChatPacket",
        "net.minecraft.network.protocol.game.ClientboundBossEventPacket",
        "net.minecraft.network.protocol.game.ClientboundPlayerCombatKillPacket",
        "net.minecraft.network.protocol.game.ClientboundSetActionBarTextPacket",
        "net.minecraft.network.protocol.game.ClientboundTabListPacket",
        "net.minecraft.network.protocol.game.ClientboundPlayerInfoUpdatePacket",
        "net.minecraft.network.protocol.game.ClientboundContainerClosePacket",
        "net.minecraft.network.protocol.game.ClientboundSetTimePacket",
        "net.minecraft.network.protocol.game.ClientboundChunkBatchFinishedPacket",
        "net.minecraft.network.protocol.game.ClientboundForgetLevelChunkPacket",
        "net.minecraft.network.protocol.game.ClientboundSetChunkCacheCenterPacket",
        "net.minecraft.network.protocol.game.ClientboundSetChunkCacheRadiusPacket",
        "net.minecraft.network.protocol.game.ClientboundDebugChunkValuePacket",
        "net.minecraft.network.protocol.game.ClientboundChunkBatchStartPacket",
        "net.minecraft.network.protocol.game.ClientboundLevelChunkWithLightPacket",
        "net.minecraft.network.protocol.game.ClientboundLightUpdatePacket",
        "net.minecraft.network.protocol.game.ClientboundSectionBlocksUpdatePacket",
        "net.minecraft.network.protocol.game.ClientboundEntityEventPacket",
    ] {
        if classes.is_instance(env, packet, passive)? {
            return Ok(InboundPacketKind::Passive);
        }
    }

    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.game.ClientboundSetEntityMotionPacket",
    )? {
        return Ok(InboundPacketKind::Velocity {
            entity: call_method(env, packet, &MOJANG.network.motion_entity, &[])?.i()?,
        });
    }

    if version == GameVersion::V26_4
        && classes.is_instance(
            env,
            packet,
            "net.minecraft.network.protocol.game.ClientboundAddEntityMotionPacket",
        )?
    {
        return Ok(InboundPacketKind::Velocity {
            entity: call_method(env, packet, &MOJANG.network.add_motion_entity, &[])?.i()?,
        });
    }

    if version != GameVersion::V26_4
        && classes.is_instance(
            env,
            packet,
            "net.minecraft.network.protocol.game.ClientboundExplodePacket",
        )?
    {
        return Ok(InboundPacketKind::Explosion);
    }

    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.game.ClientboundMoveEntityPacket",
    )? {
        return Ok(InboundPacketKind::Movement {
            entity: field_int(env, packet, &MOJANG.network.move_entity)?,
            teleport: false,
        });
    }

    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.game.ClientboundEntityPositionSyncPacket",
    )? {
        return Ok(InboundPacketKind::Movement {
            entity: call_method(env, packet, &MOJANG.network.sync_entity, &[])?.i()?,
            teleport: true,
        });
    }

    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.game.ClientboundTeleportEntityPacket",
    )? {
        return Ok(InboundPacketKind::Movement {
            entity: call_method(env, packet, &MOJANG.network.teleport_entity, &[])?.i()?,
            teleport: true,
        });
    }

    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.game.ClientboundRemoveEntitiesPacket",
    )? {
        return env.with_local_frame(4, |env| {
            let member = match version {
                GameVersion::V26_2 => &MOJANG.network.removed_entities_26_2,
                _ => &MOJANG.network.removed_entities,
            };
            let entities = call_object(env, packet, member)?;
            let entities = call_object(env, &entities, &MOJANG.network.to_int_array)?;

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
    version: GameVersion,
    packet: &JObject,
    base: Vec3,
) -> Result<Option<Vec3>, SdkError> {
    env.with_local_frame(8, |env| {
        if classes.is_instance(
            env,
            packet,
            "net.minecraft.network.protocol.game.ClientboundEntityPositionSyncPacket",
        )? {
            if version == GameVersion::V26_2 {
                let values = call_object(env, packet, &MOJANG.network.sync_values)?;
                let end = call_object(env, &values, &MOJANG.network.values_position)?;

                return Ok(Some(camera::vector(env, &end)?));
            }

            let path = call_object(env, packet, &MOJANG.network.sync_position)?;
            let end = call_object(env, &path, &MOJANG.entity.end_position)?;

            return Ok(Some(camera::vector(env, &end)?));
        }

        if !classes.is_instance(
            env,
            packet,
            "net.minecraft.network.protocol.game.ClientboundMoveEntityPacket",
        )? || !call_bool(env, packet, &MOJANG.network.move_has_position)?
        {
            return Ok(None);
        }

        let codec = classes.new_object(env, &MOJANG.network.new_delta_codec, &[])?;
        let base = classes.new_object(
            env,
            &MOJANG.world.new_vec,
            &[
                JValue::Double(base.x),
                JValue::Double(base.y),
                JValue::Double(base.z),
            ],
        )?;

        call_method(
            env,
            &codec,
            &MOJANG.network.set_codec_base,
            &[JValue::Object(&base)],
        )?;

        if version == GameVersion::V26_2 {
            let x = call_method(env, packet, &MOJANG.network.move_delta_x, &[])?.s()?;
            let y = call_method(env, packet, &MOJANG.network.move_delta_y, &[])?.s()?;
            let z = call_method(env, packet, &MOJANG.network.move_delta_z, &[])?.s()?;

            let end = call_method(
                env,
                &codec,
                &MOJANG.network.decode_offset,
                &[
                    JValue::Long(x.into()),
                    JValue::Long(y.into()),
                    JValue::Long(z.into()),
                ],
            )?
            .l()?;

            return Ok(Some(camera::vector(env, &end)?));
        }

        let delta = call_object(env, packet, &MOJANG.network.move_delta)?;
        let path = call_method(
            env,
            &delta,
            &MOJANG.network.decode_delta,
            &[JValue::Object(&codec)],
        )?
        .l()?;
        let end = call_object(env, &path, &MOJANG.entity.end_position)?;

        Ok(Some(camera::vector(env, &end)?))
    })
}

pub(crate) fn velocity(
    env: &mut Env,
    classes: &GameClasses,
    version: GameVersion,
    packet: &JObject,
) -> Result<Option<Vec3>, SdkError> {
    env.with_local_frame(8, |env| {
        if classes.is_instance(
            env,
            packet,
            "net.minecraft.network.protocol.game.ClientboundSetEntityMotionPacket",
        )? {
            let movement = call_object(env, packet, &MOJANG.network.motion_movement)?;

            if movement.is_null() {
                return Ok(None);
            }

            return Ok(Some(camera::vector(env, &movement)?));
        }

        if version == GameVersion::V26_4
            && classes.is_instance(
                env,
                packet,
                "net.minecraft.network.protocol.game.ClientboundAddEntityMotionPacket",
            )?
        {
            let impulse = call_object(env, packet, &MOJANG.network.add_motion_impulse)?;

            if impulse.is_null() {
                return Ok(None);
            }

            return Ok(Some(camera::vector(env, &impulse)?));
        }

        if version != GameVersion::V26_4
            && classes.is_instance(
                env,
                packet,
                "net.minecraft.network.protocol.game.ClientboundExplodePacket",
            )?
        {
            let optional = call_object(env, packet, &MOJANG.network.explode_knockback)?;

            if optional.is_null()
                || !call_bool(env, &optional, &MOJANG.network.optional_is_present)?
            {
                return Ok(None);
            }

            let movement = call_object(env, &optional, &MOJANG.network.optional_get)?;

            if movement.is_null() {
                return Ok(None);
            }

            return Ok(Some(camera::vector(env, &movement)?));
        }

        Ok(None)
    })
}

pub(crate) fn scale_velocity(
    env: &mut Env,
    classes: &GameClasses,
    version: GameVersion,
    packet: &JObject,
    horizontal: f64,
    vertical: f64,
) -> Result<bool, SdkError> {
    env.with_local_frame(8, |env| {
        let movement = if classes.is_instance(
            env,
            packet,
            "net.minecraft.network.protocol.game.ClientboundSetEntityMotionPacket",
        )? {
            let movement = call_object(env, packet, &MOJANG.network.motion_movement)?;

            if movement.is_null() {
                return Ok(false);
            }

            movement
        } else if version == GameVersion::V26_4
            && classes.is_instance(
                env,
                packet,
                "net.minecraft.network.protocol.game.ClientboundAddEntityMotionPacket",
            )?
        {
            let impulse = call_object(env, packet, &MOJANG.network.add_motion_impulse)?;

            if impulse.is_null() {
                return Ok(false);
            }

            impulse
        } else if version != GameVersion::V26_4
            && classes.is_instance(
                env,
                packet,
                "net.minecraft.network.protocol.game.ClientboundExplodePacket",
            )?
        {
            let optional = call_object(env, packet, &MOJANG.network.explode_knockback)?;

            if optional.is_null()
                || !call_bool(env, &optional, &MOJANG.network.optional_is_present)?
            {
                return Ok(false);
            }

            let movement = call_object(env, &optional, &MOJANG.network.optional_get)?;

            if movement.is_null() {
                return Ok(false);
            }

            movement
        } else {
            return Ok(false);
        };

        let x = field_double(env, &movement, &MOJANG.world.vec_x)?;
        let y = field_double(env, &movement, &MOJANG.world.vec_y)?;
        let z = field_double(env, &movement, &MOJANG.world.vec_z)?;

        set_field_double(env, &movement, &MOJANG.world.vec_x, x * horizontal)?;
        set_field_double(env, &movement, &MOJANG.world.vec_y, y * vertical)?;
        set_field_double(env, &movement, &MOJANG.world.vec_z, z * horizontal)?;

        Ok(true)
    })
}

pub(crate) fn outbound_kind(
    env: &mut Env,
    classes: &GameClasses,
    packet: &JObject,
) -> Result<OutboundPacketKind, SdkError> {
    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.game.ServerboundMovePlayerPacket",
    )? {
        if !call_bool(env, packet, &MOJANG.network.move_player_has_position)? {
            return Ok(OutboundPacketKind::PlayerMove { position: None });
        }

        return Ok(OutboundPacketKind::PlayerMove {
            position: Some(Vec3 {
                x: field_double(env, packet, &MOJANG.network.move_player_x)?,
                y: field_double(env, packet, &MOJANG.network.move_player_y)?,
                z: field_double(env, packet, &MOJANG.network.move_player_z)?,
            }),
        });
    }

    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.game.ServerboundPlayerActionPacket",
    )? {
        return Ok(OutboundPacketKind::Digging);
    }

    if classes.is_instance(
        env,
        packet,
        "net.minecraft.network.protocol.game.ServerboundUseItemPacket",
    )? {
        return Ok(OutboundPacketKind::UseItem);
    }

    Ok(OutboundPacketKind::Other)
}

pub(crate) fn process(
    env: &mut Env,
    connection: &JObject,
    packet: &JObject,
) -> Result<(), SdkError> {
    if !call_bool(env, connection, &MOJANG.network.is_connected)? {
        return Ok(());
    }

    env.with_local_frame(4, |env| {
        let listener = call_object(env, connection, &MOJANG.network.packet_listener)?;

        if listener.is_null() {
            return Ok(());
        }

        call_method(
            env,
            packet,
            &MOJANG.network.handle_packet,
            &[JValue::Object(&listener)],
        )?;

        Ok(())
    })
}

pub(crate) fn send(env: &mut Env, connection: &JObject, packet: &JObject) -> Result<(), SdkError> {
    if !call_bool(env, connection, &MOJANG.network.is_connected)? {
        return Ok(());
    }

    call_method(
        env,
        connection,
        &MOJANG.network.send_packet,
        &[
            JValue::Object(packet),
            JValue::Object(&JObject::null()),
            JValue::Bool(true),
        ],
    )?;

    Ok(())
}
