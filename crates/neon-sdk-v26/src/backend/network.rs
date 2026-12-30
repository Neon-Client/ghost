use jni::{Env, objects::JObject};
use neon_jvm::{Member, call_bool, call_object, call_string, elements, field_object};
use neon_sdk::{InboundPacketKind, OutboundPacketKind, SdkError, TabEntry, Vec3};

use super::ModernBackend;
use crate::{mappings::MOJANG, packet};

const ONLINE_PLAYERS: Member = Member::new(
    "net.minecraft.client.multiplayer.ClientPacketListener",
    "getOnlinePlayers",
    "()Ljava/util/Collection;",
);
const PLAYER_INFO_PROFILE: Member = Member::new(
    "net.minecraft.client.multiplayer.PlayerInfo",
    "getProfile",
    "()Lcom/mojang/authlib/GameProfile;",
);
const PROFILE_NAME: Member = Member::new(
    "com.mojang.authlib.GameProfile",
    "name",
    "()Ljava/lang/String;",
);
const PROFILE_PROPERTIES: Member = Member::new(
    "com.mojang.authlib.GameProfile",
    "properties",
    "()Lcom/mojang/authlib/properties/PropertyMap;",
);
const PROPERTIES_EMPTY: Member = Member::new(
    "com.mojang.authlib.properties.PropertyMap",
    "isEmpty",
    "()Z",
);

impl ModernBackend {
    pub(super) fn tab_list(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Vec<TabEntry>, SdkError> {
        env.with_local_frame(8, |env| {
            let player = field_object(env, minecraft, &MOJANG.client.player)?;

            if player.is_null() {
                return Ok(Vec::new());
            }

            let connection = field_object(env, &player, &MOJANG.entity.connection)?;

            if connection.is_null() {
                return Ok(Vec::new());
            }

            let infos = call_object(env, &connection, &ONLINE_PLAYERS)?;
            let mut entries = Vec::new();

            for info in elements(env, &infos)? {
                let entry = env.with_local_frame(8, |env| {
                    let profile = call_object(env, &info, &PLAYER_INFO_PROFILE)?;

                    if profile.is_null() {
                        return Ok::<_, SdkError>(None);
                    }

                    let name = call_string(env, &profile, &PROFILE_NAME)?.unwrap_or_default();
                    let properties = call_object(env, &profile, &PROFILE_PROPERTIES)?;
                    let textured =
                        !properties.is_null() && !call_bool(env, &properties, &PROPERTIES_EMPTY)?;

                    Ok(Some(TabEntry { name, textured }))
                })?;

                entries.extend(entry);
            }

            Ok(entries)
        })
    }

    pub(super) fn inbound_packet_kind(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<InboundPacketKind, SdkError> {
        packet::inbound_kind(env, &self.classes, self.version, packet)
    }

    pub(super) fn packet_position(
        &self,
        env: &mut Env,
        packet: &JObject,
        base: Vec3,
    ) -> Result<Option<Vec3>, SdkError> {
        packet::position(env, &self.classes, self.version, packet, base)
    }

    pub(super) fn packet_velocity(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<Option<Vec3>, SdkError> {
        packet::velocity(env, &self.classes, self.version, packet)
    }

    pub(super) fn packet_scale_velocity(
        &self,
        env: &mut Env,
        packet: &JObject,
        horizontal: f64,
        vertical: f64,
    ) -> Result<bool, SdkError> {
        packet::scale_velocity(
            env,
            &self.classes,
            self.version,
            packet,
            horizontal,
            vertical,
        )
    }

    pub(super) fn process_packet(
        &self,
        env: &mut Env,
        connection: &JObject,
        packet: &JObject,
    ) -> Result<(), SdkError> {
        packet::process(env, connection, packet)
    }

    pub(super) fn outbound_packet_kind(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<OutboundPacketKind, SdkError> {
        packet::outbound_kind(env, &self.classes, packet)
    }

    pub(super) fn send_packet(
        &self,
        env: &mut Env,
        connection: &JObject,
        packet: &JObject,
    ) -> Result<(), SdkError> {
        packet::send(env, connection, packet)
    }
}
