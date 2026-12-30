use jni::{Env, objects::JObject};
use neon_jvm::{Member, call_bool, call_object, call_string, elements, field_object};
use neon_sdk::{InboundPacketKind, OutboundPacketKind, SdkError, TabEntry, Vec3};

use super::LegacyBackend;
use crate::packet;

const PROFILE_NAME: Member = Member::new(
    "com.mojang.authlib.GameProfile",
    "getName",
    "()Ljava/lang/String;",
);
const PROFILE_PROPERTIES: Member = Member::new(
    "com.mojang.authlib.GameProfile",
    "getProperties",
    "()Lcom/mojang/authlib/properties/PropertyMap;",
);
const PROPERTIES_EMPTY: Member = Member::new(
    "com.mojang.authlib.properties.PropertyMap",
    "isEmpty",
    "()Z",
);
const MAP_KEY_SET: Member = Member::new("java.util.Map", "keySet", "()Ljava/util/Set;");
const OBJECT_TO_STRING: Member =
    Member::new("java.lang.Object", "toString", "()Ljava/lang/String;");

impl LegacyBackend {
    pub(super) fn tab_list(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Vec<TabEntry>, SdkError> {
        env.with_local_frame(8, |env| {
            let player = field_object(env, minecraft, &self.mappings.the_player)?;

            if player.is_null() {
                return Ok(Vec::new());
            }

            let handler = field_object(env, &player, &self.mappings.send_queue)?;

            if handler.is_null() {
                return Ok(Vec::new());
            }

            let mut entries = Vec::new();

            if let (Some(info_map), Some(game_profile)) = (
                &self.mappings.get_player_info_map,
                &self.mappings.get_game_profile,
            ) {
                let infos = call_object(env, &handler, info_map)?;

                if infos.is_null() {
                    return Ok(entries);
                }

                for info in elements(env, &infos)? {
                    let entry = env.with_local_frame(8, |env| {
                        let profile = call_object(env, &info, game_profile)?;

                        if profile.is_null() {
                            return Ok::<_, SdkError>(None);
                        }

                        let name = call_string(env, &profile, &PROFILE_NAME)?.unwrap_or_default();
                        let properties = call_object(env, &profile, &PROFILE_PROPERTIES)?;
                        let textured = !properties.is_null()
                            && !call_bool(env, &properties, &PROPERTIES_EMPTY)?;

                        Ok(Some(TabEntry { name, textured }))
                    })?;

                    entries.extend(entry);
                }
            } else if let Some(names) = &self.mappings.player_info_names {
                let map = field_object(env, &handler, names)?;

                if map.is_null() {
                    return Ok(entries);
                }

                let keys = call_object(env, &map, &MAP_KEY_SET)?;

                for key in elements(env, &keys)? {
                    if let Some(name) = call_string(env, &key, &OBJECT_TO_STRING)? {
                        entries.push(TabEntry {
                            name,
                            textured: true,
                        });
                    }
                }
            }

            Ok(entries)
        })
    }

    pub(super) fn inbound_packet_kind(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<InboundPacketKind, SdkError> {
        packet::inbound_kind(env, &self.classes, self.mappings, packet)
    }

    pub(super) fn packet_position(
        &self,
        env: &mut Env,
        packet: &JObject,
        base: Vec3,
    ) -> Result<Option<Vec3>, SdkError> {
        packet::position(env, &self.classes, self.mappings, packet, base)
    }

    pub(super) fn packet_velocity(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<Option<Vec3>, SdkError> {
        packet::velocity(env, &self.classes, self.mappings, packet)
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
            self.mappings,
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
        packet::process(env, self.mappings, connection, packet)
    }

    pub(super) fn outbound_packet_kind(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<OutboundPacketKind, SdkError> {
        packet::outbound_kind(env, &self.classes, self.mappings, packet)
    }

    pub(super) fn send_packet(
        &self,
        env: &mut Env,
        connection: &JObject,
        packet: &JObject,
    ) -> Result<(), SdkError> {
        packet::send(env, &self.classes, self.mappings, connection, packet)
    }
}
