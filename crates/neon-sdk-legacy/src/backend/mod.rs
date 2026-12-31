use jni::{
    Env,
    objects::{JClass, JObject},
    refs::Global,
};
use neon_jvm::{DetourError, DetourResult, GameClasses, Invocation, Member, field_object};
use neon_sdk::{
    Aabb, AmbientOcclusion, AppliedAccount, Backend, Bed, Block, BlockPos, BlockState, Camera,
    CrossbowProjectile, Enchantment, EntityType, EquipmentSlot, GameInfo, GameMethod, GameVersion,
    Hand, Handle, HurtTime, InboundPacketKind, Interpolation, ItemEnchantment, ItemIcon, ItemInfo,
    ItemKind, Loader, MappingFlavor, MouseButton, Movement, OutboundPacketKind, Perspective,
    PotionEffect, Projectile, Rotation, SdkError, Size, TabEntry, TimerStep, Vec3,
};
use parking_lot::RwLock;

use crate::mappings::{
    Mappings, V1_7_10_MCP, V1_7_10_NOTCH, V1_7_10_SRG, V1_8_9_CALAMUS, V1_8_9_MCP, V1_8_9_NOTCH,
    V1_8_9_SRG,
};

mod block;
mod chat;
mod client;
mod controls;
mod entity;
mod icon;
mod item;
mod network;
mod world;

const ENTITY_REACH: f64 = 3.0;

pub struct LegacyBackend {
    classes: GameClasses,
    mappings: &'static Mappings,
    info: GameInfo,
    entity_types: RwLock<Vec<(Global<JClass<'static>>, EntityType)>>,
}

impl LegacyBackend {
    pub fn new(
        classes: GameClasses,
        version: GameVersion,
        flavor: MappingFlavor,
        loader: Loader,
    ) -> Option<Self> {
        let mappings = match (version, flavor) {
            (GameVersion::V1_8_9, MappingFlavor::Notch) => &V1_8_9_NOTCH,
            (GameVersion::V1_8_9, MappingFlavor::Srg) => &V1_8_9_SRG,
            (GameVersion::V1_8_9, MappingFlavor::Mcp) => &V1_8_9_MCP,
            (GameVersion::V1_8_9, MappingFlavor::Calamus) => &V1_8_9_CALAMUS,
            (GameVersion::V1_7_10, MappingFlavor::Notch) => &V1_7_10_NOTCH,
            (GameVersion::V1_7_10, MappingFlavor::Srg) => &V1_7_10_SRG,
            (GameVersion::V1_7_10, MappingFlavor::Mcp) => &V1_7_10_MCP,
            _ => return None,
        };

        Some(Self {
            classes,
            mappings,
            info: GameInfo {
                version,
                mappings: flavor,
                loader,
            },
            entity_types: RwLock::new(Vec::new()),
        })
    }

    fn minecraft_local<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>, SdkError> {
        let minecraft = self
            .classes
            .call_static_object(env, &self.mappings.get_minecraft, &[])?;

        non_null(minecraft, "Minecraft")
    }

    fn player_local<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>, SdkError> {
        let minecraft = self.minecraft_local(env)?;
        let player = field_object(env, &minecraft, &self.mappings.the_player)?;

        non_null(player, "thePlayer")
    }

    fn optional_field(
        &self,
        env: &mut Env,
        object: &JObject,
        member: &Member,
    ) -> Result<Option<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let value = field_object(env, object, member)?;

            if value.is_null() {
                return Ok(None);
            }

            Ok(Some(env.new_global_ref(value)?))
        })
    }
}

impl Backend for LegacyBackend {
    fn info(&self) -> GameInfo {
        self.info
    }

    fn classes(&self) -> &GameClasses {
        &self.classes
    }

    fn method(&self, method: GameMethod) -> Member {
        match method {
            GameMethod::GameTick => self.mappings.tick,
            GameMethod::Frame => self.mappings.frame,
            GameMethod::BeforeHand => self.mappings.end_start_section,
            GameMethod::AfterHand => self.mappings.end_section,
            GameMethod::SendChatMessage => self.mappings.send_chat_message,
            GameMethod::BlockReach => self.mappings.block_reach_distance,
            GameMethod::EntityReach => self.mappings.get_mouse_over,
            GameMethod::ReceivePacket => self.mappings.receive_packet,
            GameMethod::SendPacket => self.mappings.send_packet,
            GameMethod::AttackEntity => self.mappings.attack_entity,
            GameMethod::AttackSlowdown => self.mappings.attack_target_entity,
            GameMethod::SetSprinting => self.mappings.local_set_sprinting,
            GameMethod::AdvanceTimer => self.mappings.update_timer,
        }
    }

    fn minecraft(&self, env: &mut Env) -> Result<Handle, SdkError> {
        LegacyBackend::minecraft(self, env)
    }

    fn release_mouse(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::release_mouse(self, env, minecraft)
    }

    fn has_screen(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::has_screen(self, env, minecraft)
    }

    fn is_chat_open(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::is_chat_open(self, env, minecraft)
    }

    fn grab_mouse(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        LegacyBackend::grab_mouse(self, env, minecraft)
    }

    fn has_focus(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::has_focus(self, env, minecraft)
    }

    fn mouse_sensitivity(&self, env: &mut Env, minecraft: &JObject) -> Result<f32, SdkError> {
        LegacyBackend::mouse_sensitivity(self, env, minecraft)
    }

    fn perspective(&self, env: &mut Env, minecraft: &JObject) -> Result<Perspective, SdkError> {
        LegacyBackend::perspective(self, env, minecraft)
    }

    fn set_perspective(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        perspective: Perspective,
    ) -> Result<(), SdkError> {
        LegacyBackend::set_perspective(self, env, minecraft, perspective)
    }

    fn is_button_held(&self, env: &mut Env, button: MouseButton) -> Result<bool, SdkError> {
        LegacyBackend::is_button_held(self, env, button)
    }

    fn press(
        &self,
        env: &mut Env,
        _minecraft: &JObject,
        button: MouseButton,
        down: bool,
    ) -> Result<(), SdkError> {
        LegacyBackend::press(self, env, _minecraft, button, down)
    }

    fn reset_attack_delay(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        LegacyBackend::reset_attack_delay(self, env, minecraft)
    }

    fn break_delay(&self, env: &mut Env, minecraft: &JObject) -> Result<i32, SdkError> {
        LegacyBackend::break_delay(self, env, minecraft)
    }

    fn set_break_delay(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        ticks: i32,
    ) -> Result<(), SdkError> {
        LegacyBackend::set_break_delay(self, env, minecraft, ticks)
    }

    fn run_queued_packets(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        LegacyBackend::run_queued_packets(self, env, minecraft)
    }

    fn click(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        button: MouseButton,
    ) -> Result<(), SdkError> {
        LegacyBackend::click(self, env, minecraft, button)
    }

    fn entity_reach<'local>(
        &self,
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
        reach: &dyn Fn(&mut Env, f64) -> Result<f64, DetourError>,
    ) -> DetourResult<'local> {
        LegacyBackend::entity_reach(self, env, invocation, reach)
    }

    fn translated_protocol(&self, _env: &mut Env) -> Result<Option<i32>, SdkError> {
        Ok(None)
    }

    fn is_local_server(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::is_local_server(self, env, minecraft)
    }

    fn tab_list(&self, env: &mut Env, minecraft: &JObject) -> Result<Vec<TabEntry>, SdkError> {
        LegacyBackend::tab_list(self, env, minecraft)
    }

    fn crosshair_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        LegacyBackend::crosshair_entity(self, env, minecraft)
    }

    fn crosshair_on_block(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::crosshair_on_block(self, env, minecraft)
    }

    fn crosshair_block(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<BlockPos>, SdkError> {
        LegacyBackend::crosshair_block(self, env, minecraft)
    }

    fn player_selected_slot(&self, env: &mut Env, player: &JObject) -> Result<i32, SdkError> {
        LegacyBackend::player_selected_slot(self, env, player)
    }

    fn player_select_slot(
        &self,
        env: &mut Env,
        player: &JObject,
        slot: i32,
    ) -> Result<(), SdkError> {
        LegacyBackend::player_select_slot(self, env, player, slot)
    }

    fn player_is_creative(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::player_is_creative(self, env, player)
    }

    fn player_hotbar_item(
        &self,
        env: &mut Env,
        player: &JObject,
        slot: i32,
    ) -> Result<Option<Handle>, SdkError> {
        LegacyBackend::player_hotbar_item(self, env, player, slot)
    }

    fn level_block_hardness(
        &self,
        env: &mut Env,
        level: &JObject,
        position: BlockPos,
    ) -> Result<f32, SdkError> {
        LegacyBackend::level_block_hardness(self, env, level, position)
    }

    fn item_mining_speed(
        &self,
        env: &mut Env,
        stack: &JObject,
        level: &JObject,
        position: BlockPos,
    ) -> Result<f32, SdkError> {
        LegacyBackend::item_mining_speed(self, env, stack, level, position)
    }

    fn item_enchantment_level(
        &self,
        env: &mut Env,
        stack: &JObject,
        _level: &JObject,
        enchantment: Enchantment,
    ) -> Result<i32, SdkError> {
        LegacyBackend::item_enchantment_level(self, env, stack, enchantment)
    }

    fn inbound_packet_kind(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<InboundPacketKind, SdkError> {
        LegacyBackend::inbound_packet_kind(self, env, packet)
    }

    fn packet_position(
        &self,
        env: &mut Env,
        packet: &JObject,
        base: Vec3,
    ) -> Result<Option<Vec3>, SdkError> {
        LegacyBackend::packet_position(self, env, packet, base)
    }

    fn packet_velocity(&self, env: &mut Env, packet: &JObject) -> Result<Option<Vec3>, SdkError> {
        LegacyBackend::packet_velocity(self, env, packet)
    }

    fn packet_scale_velocity(
        &self,
        env: &mut Env,
        packet: &JObject,
        horizontal: f64,
        vertical: f64,
    ) -> Result<bool, SdkError> {
        LegacyBackend::packet_scale_velocity(self, env, packet, horizontal, vertical)
    }

    fn process_packet(
        &self,
        env: &mut Env,
        connection: &JObject,
        packet: &JObject,
    ) -> Result<(), SdkError> {
        LegacyBackend::process_packet(self, env, connection, packet)
    }

    fn outbound_packet_kind(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<OutboundPacketKind, SdkError> {
        LegacyBackend::outbound_packet_kind(self, env, packet)
    }

    fn send_packet(
        &self,
        env: &mut Env,
        connection: &JObject,
        packet: &JObject,
    ) -> Result<(), SdkError> {
        LegacyBackend::send_packet(self, env, connection, packet)
    }

    fn set_sprint_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        LegacyBackend::set_sprint_key(self, env, minecraft, down)
    }

    fn press_jump_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        LegacyBackend::press_jump_key(self, env, minecraft, down)
    }

    fn is_jump_key_held(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::is_jump_key_held(self, env, minecraft)
    }

    fn set_sneak_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        LegacyBackend::set_sneak_key(self, env, minecraft, down)
    }

    fn is_sneak_key_held(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::is_sneak_key_held(self, env, minecraft)
    }

    fn camera(&self, env: &mut Env, minecraft: &JObject) -> Result<Camera, SdkError> {
        LegacyBackend::camera(self, env, minecraft)
    }

    fn local_player(&self, env: &mut Env, minecraft: &JObject) -> Result<Option<Handle>, SdkError> {
        LegacyBackend::local_player(self, env, minecraft)
    }

    fn level(&self, env: &mut Env, minecraft: &JObject) -> Result<Option<Handle>, SdkError> {
        LegacyBackend::level(self, env, minecraft)
    }

    fn level_entities(&self, env: &mut Env, level: &JObject) -> Result<Vec<Handle>, SdkError> {
        LegacyBackend::level_entities(self, env, level)
    }

    fn level_players(&self, env: &mut Env, level: &JObject) -> Result<Vec<Handle>, SdkError> {
        LegacyBackend::level_players(self, env, level)
    }

    fn level_collisions(
        &self,
        env: &mut Env,
        level: &JObject,
        entity: &JObject,
        area: Aabb,
    ) -> Result<Vec<Aabb>, SdkError> {
        LegacyBackend::level_collisions(self, env, level, entity, area)
    }

    fn level_friction(
        &self,
        env: &mut Env,
        level: &JObject,
        position: Vec3,
    ) -> Result<f32, SdkError> {
        LegacyBackend::level_friction(self, env, level, position)
    }

    fn level_clip_blocks(
        &self,
        env: &mut Env,
        level: &JObject,
        _entity: &JObject,
        from: Vec3,
        to: Vec3,
    ) -> Result<Option<Vec3>, SdkError> {
        LegacyBackend::level_clip_blocks(self, env, level, from, to)
    }

    fn level_is_liquid(
        &self,
        env: &mut Env,
        level: &JObject,
        position: Vec3,
    ) -> Result<bool, SdkError> {
        LegacyBackend::level_is_liquid(self, env, level, position)
    }

    fn level_entity(
        &self,
        env: &mut Env,
        level: &JObject,
        id: i32,
    ) -> Result<Option<Handle>, SdkError> {
        LegacyBackend::level_entity(self, env, level, id)
    }

    fn level_chunks(&self, env: &mut Env, level: &JObject) -> Result<Vec<Handle>, SdkError> {
        LegacyBackend::level_chunks(self, env, level)
    }

    fn level_block_state(
        &self,
        env: &mut Env,
        level: &JObject,
        position: BlockPos,
    ) -> Result<BlockState, SdkError> {
        LegacyBackend::level_block_state(self, env, level, position)
    }

    fn chunk_beds(&self, env: &mut Env, chunk: &JObject) -> Result<Vec<Bed>, SdkError> {
        LegacyBackend::chunk_beds(self, env, chunk)
    }

    fn items(&self, env: &mut Env) -> Result<Vec<ItemInfo>, SdkError> {
        LegacyBackend::items(self, env)
    }

    fn item_block_states(&self, env: &mut Env, id: &str) -> Result<Vec<BlockState>, SdkError> {
        LegacyBackend::item_block_states(self, env, id)
    }

    fn item_icons(&self, env: &mut Env, ids: &[String]) -> Result<Vec<Option<ItemIcon>>, SdkError> {
        LegacyBackend::item_icons(self, env, ids)
    }

    fn ambient_occlusion(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<AmbientOcclusion, SdkError> {
        LegacyBackend::ambient_occlusion(self, env, minecraft)
    }

    fn set_ambient_occlusion(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        mode: AmbientOcclusion,
    ) -> Result<(), SdkError> {
        LegacyBackend::set_ambient_occlusion(self, env, minecraft, mode)
    }

    fn reload_chunks(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        LegacyBackend::reload_chunks(self, env, minecraft)
    }

    fn block(&self, env: &mut Env, state: BlockState) -> Result<Block, SdkError> {
        LegacyBackend::block(self, env, state)
    }

    fn block_item(&self, env: &mut Env, state: BlockState) -> Result<Handle, SdkError> {
        LegacyBackend::block_item(self, env, state)
    }

    fn entity_id(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError> {
        LegacyBackend::entity_id(self, env, entity)
    }

    fn entity_server_position(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError> {
        LegacyBackend::entity_server_position(self, env, entity)
    }

    fn entity_is_alive(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_alive(self, env, entity)
    }

    fn entity_is_living(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_living(self, env, entity)
    }

    fn entity_is_local_authoritative(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_local_authoritative(self, env, entity)
    }

    fn entity_is_spectator(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_spectator(self, env, entity)
    }

    fn entity_is_invisible(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_invisible(self, env, entity)
    }

    fn entity_is_teammate(
        &self,
        env: &mut Env,
        entity: &JObject,
        other: &JObject,
    ) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_teammate(self, env, entity, other)
    }

    fn living_hurt_time(&self, env: &mut Env, entity: &JObject) -> Result<HurtTime, SdkError> {
        LegacyBackend::living_hurt_time(self, env, entity)
    }

    fn player_is_moving(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::player_is_moving(self, env, player)
    }

    fn player_attack_cooldown(&self, _env: &mut Env, _player: &JObject) -> Result<f32, SdkError> {
        Ok(1.0)
    }

    fn player_knockback_strength(&self, env: &mut Env, player: &JObject) -> Result<f32, SdkError> {
        LegacyBackend::player_knockback_strength(self, env, player)
    }

    fn player_attribute_reach(&self, _env: &mut Env, _player: &JObject) -> Result<f64, SdkError> {
        Ok(ENTITY_REACH)
    }

    fn player_is_using_item(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::player_is_using_item(self, env, player)
    }

    fn player_item_use_remaining(&self, env: &mut Env, player: &JObject) -> Result<i32, SdkError> {
        LegacyBackend::player_item_use_remaining(self, env, player)
    }

    fn player_held_item(
        &self,
        env: &mut Env,
        player: &JObject,
        hand: Hand,
    ) -> Result<Option<Handle>, SdkError> {
        LegacyBackend::player_held_item(self, env, player, hand)
    }

    fn item_kind(&self, env: &mut Env, stack: &JObject) -> Result<ItemKind, SdkError> {
        LegacyBackend::item_kind(self, env, stack)
    }

    fn item_use_duration(
        &self,
        env: &mut Env,
        stack: &JObject,
        user: &JObject,
    ) -> Result<i32, SdkError> {
        LegacyBackend::item_use_duration(self, env, stack, user)
    }

    fn item_crossbow_projectile(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Option<CrossbowProjectile>, SdkError> {
        LegacyBackend::item_crossbow_projectile(self, env, stack)
    }

    fn player_inherited_motion(&self, _env: &mut Env, _player: &JObject) -> Result<Vec3, SdkError> {
        Ok(Vec3::ZERO)
    }

    fn player_unbobbed_eye_position(
        &self,
        env: &mut Env,
        player: &JObject,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError> {
        LegacyBackend::player_unbobbed_eye_position(self, env, player, partial_tick)
    }

    fn player_movement(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<Option<Movement>, SdkError> {
        LegacyBackend::player_movement(self, env, player)
    }

    fn player_was_sprinting(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::player_was_sprinting(self, env, player)
    }

    fn player_set_jump_delay(
        &self,
        env: &mut Env,
        player: &JObject,
        ticks: i32,
    ) -> Result<(), SdkError> {
        LegacyBackend::player_set_jump_delay(self, env, player, ticks)
    }

    fn player_send_attack_and_swing(
        &self,
        env: &mut Env,
        player: &JObject,
        target: &JObject,
    ) -> Result<(), SdkError> {
        LegacyBackend::player_send_attack_and_swing(self, env, player, target)
    }

    fn player_send_swing(&self, env: &mut Env, player: &JObject) -> Result<(), SdkError> {
        LegacyBackend::player_send_swing(self, env, player)
    }

    fn attack_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
        target: &JObject,
    ) -> Result<(), SdkError> {
        LegacyBackend::attack_entity(self, env, minecraft, player, target)
    }

    fn entity_bounding_box(&self, env: &mut Env, entity: &JObject) -> Result<Aabb, SdkError> {
        LegacyBackend::entity_bounding_box(self, env, entity)
    }

    fn entity_previous_position(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError> {
        LegacyBackend::entity_previous_position(self, env, entity)
    }

    fn entity_velocity(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError> {
        LegacyBackend::entity_velocity(self, env, entity)
    }

    fn entity_set_velocity(
        &self,
        env: &mut Env,
        entity: &JObject,
        velocity: Vec3,
    ) -> Result<(), SdkError> {
        LegacyBackend::entity_set_velocity(self, env, entity, velocity)
    }

    fn entity_eye_height(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError> {
        LegacyBackend::entity_eye_height(self, env, entity)
    }

    fn entity_is_sprinting(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_sprinting(self, env, entity)
    }

    fn entity_set_sprinting(
        &self,
        env: &mut Env,
        entity: &JObject,
        sprinting: bool,
    ) -> Result<(), SdkError> {
        LegacyBackend::entity_set_sprinting(self, env, entity, sprinting)
    }

    fn entity_ticks_existed(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError> {
        LegacyBackend::entity_ticks_existed(self, env, entity)
    }

    fn entity_is_on_fire(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_on_fire(self, env, entity)
    }

    fn entity_is_in_liquid(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_in_liquid(self, env, entity)
    }

    fn entity_is_on_climbable(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_on_climbable(self, env, entity)
    }

    fn advance_timer<'local>(
        &self,
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
        advance: &dyn Fn(&mut Env, TimerStep) -> Result<TimerStep, DetourError>,
    ) -> DetourResult<'local> {
        LegacyBackend::advance_timer(self, env, invocation, advance)
    }

    fn entity_interpolation(
        &self,
        env: &mut Env,
        entity: &JObject,
        _ticks: usize,
    ) -> Result<Interpolation, SdkError> {
        LegacyBackend::entity_interpolation(self, env, entity, _ticks)
    }

    fn entity_is_remote_player(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::entity_is_remote_player(self, env, entity)
    }

    fn entity_position(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError> {
        LegacyBackend::entity_position(self, env, entity)
    }

    fn entity_interpolated_position(
        &self,
        env: &mut Env,
        entity: &JObject,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError> {
        LegacyBackend::entity_interpolated_position(self, env, entity, partial_tick)
    }

    fn entity_size(&self, env: &mut Env, entity: &JObject) -> Result<Size, SdkError> {
        LegacyBackend::entity_size(self, env, entity)
    }

    fn entity_rotation(&self, env: &mut Env, entity: &JObject) -> Result<Rotation, SdkError> {
        LegacyBackend::entity_rotation(self, env, entity)
    }

    fn entity_turn(
        &self,
        env: &mut Env,
        entity: &JObject,
        delta_yaw: f32,
        delta_pitch: f32,
    ) -> Result<(), SdkError> {
        LegacyBackend::entity_turn(self, env, entity, delta_yaw, delta_pitch)
    }

    fn entity_on_ground(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::entity_on_ground(self, env, entity)
    }

    fn entity_name(&self, env: &mut Env, entity: &JObject) -> Result<String, SdkError> {
        LegacyBackend::entity_name(self, env, entity)
    }

    fn entity_display_name(&self, env: &mut Env, entity: &JObject) -> Result<String, SdkError> {
        LegacyBackend::entity_display_name(self, env, entity)
    }

    fn entity_type(&self, env: &mut Env, entity: &JObject) -> Result<EntityType, SdkError> {
        LegacyBackend::entity_type(self, env, entity)
    }

    fn entity_projectile(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Option<Projectile>, SdkError> {
        LegacyBackend::entity_projectile(self, env, entity)
    }

    fn entity_projectile_item(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        LegacyBackend::entity_projectile_item(self, env, entity)
    }

    fn living_health(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError> {
        LegacyBackend::living_health(self, env, entity)
    }

    fn living_max_health(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError> {
        LegacyBackend::living_max_health(self, env, entity)
    }

    fn living_armor(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError> {
        LegacyBackend::living_armor(self, env, entity)
    }

    fn living_equipment(
        &self,
        env: &mut Env,
        entity: &JObject,
        slot: EquipmentSlot,
    ) -> Result<Option<Handle>, SdkError> {
        LegacyBackend::living_equipment(self, env, entity, slot)
    }

    fn item_count(&self, env: &mut Env, stack: &JObject) -> Result<i32, SdkError> {
        LegacyBackend::item_count(self, env, stack)
    }

    fn item_durability(&self, env: &mut Env, stack: &JObject) -> Result<Option<f32>, SdkError> {
        LegacyBackend::item_durability(self, env, stack)
    }

    fn item_potion_effects(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Vec<PotionEffect>, SdkError> {
        LegacyBackend::item_potion_effects(self, env, stack)
    }

    fn is_shift_held(&self, env: &mut Env) -> Result<bool, SdkError> {
        LegacyBackend::is_shift_held(self, env)
    }

    fn is_inventory_open(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::is_inventory_open(self, env, minecraft)
    }

    fn is_container_open(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        LegacyBackend::is_container_open(self, env, minecraft)
    }

    fn open_inventory(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
    ) -> Result<(), SdkError> {
        LegacyBackend::open_inventory(self, env, minecraft, player)
    }

    fn close_container(&self, env: &mut Env, player: &JObject) -> Result<(), SdkError> {
        LegacyBackend::close_container(self, env, player)
    }

    fn hovered_slot(&self, env: &mut Env, minecraft: &JObject) -> Result<Option<i32>, SdkError> {
        LegacyBackend::hovered_slot(self, env, minecraft)
    }

    fn click_slot(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
        slot: i32,
        button: i32,
        quick_move: bool,
    ) -> Result<(), SdkError> {
        LegacyBackend::click_slot(self, env, minecraft, player, slot, button, quick_move)
    }

    fn item_enchantments(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Vec<ItemEnchantment>, SdkError> {
        LegacyBackend::item_enchantments(self, env, stack)
    }

    fn player_skin(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<Option<neon_sdk::SkinImage>, SdkError> {
        LegacyBackend::player_skin(self, env, player)
    }

    fn send_chat(&self, env: &mut Env, message: &str) -> Result<(), SdkError> {
        LegacyBackend::send_chat(self, env, message)
    }

    fn display_client_message(&self, env: &mut Env, message: &str) -> Result<(), SdkError> {
        LegacyBackend::display_client_message(self, env, message)
    }

    fn apply_account(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        account: &AppliedAccount,
    ) -> Result<(), SdkError> {
        LegacyBackend::apply_account(self, env, minecraft, account)
    }

    fn install_player_hooks(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install(env, &self.classes, self.mappings)
    }

    fn install_nametag_filter(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_nametag_filter(env, &self.classes, self.mappings)
    }

    fn install_entity_highlight(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::highlight::install(env, &self.classes, self.mappings)
    }

    fn install_legacy_raytrace(&self, _env: &mut Env) -> Result<(), SdkError> {
        Ok(())
    }

    fn install_velocity_hook(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_velocity_hook(env, &self.classes, self.mappings)
    }

    fn install_camera_hooks(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_camera_hooks(env, &self.classes, self.mappings)
    }

    fn install_freecam_hooks(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_freecam_hooks(env, &self.classes, self.mappings)
    }

    fn create_camera_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
    ) -> Result<Handle, SdkError> {
        LegacyBackend::create_camera_entity(self, env, minecraft, player)
    }

    fn set_view_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        entity: &JObject,
    ) -> Result<(), SdkError> {
        LegacyBackend::set_view_entity(self, env, minecraft, entity)
    }

    fn entity_set_view_state(
        &self,
        env: &mut Env,
        entity: &JObject,
        previous: Vec3,
        current: Vec3,
        previous_rotation: Rotation,
        rotation: Rotation,
    ) -> Result<(), SdkError> {
        LegacyBackend::entity_set_view_state(
            self,
            env,
            entity,
            previous,
            current,
            previous_rotation,
            rotation,
        )
    }

    fn install_hud_item_renderer(&self, _env: &mut Env) -> Result<(), SdkError> {
        Ok(())
    }

    fn install_block_filter(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_block_filter(env, &self.classes, self.mappings)
    }

    fn install_full_bright(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_full_bright(env, &self.classes, self.mappings)
    }

    fn render_hud_items(&self, env: &mut Env) -> Result<(), SdkError> {
        LegacyBackend::render_hud_items(self, env)
    }

    fn gui_size(&self, env: &mut Env) -> Result<[i32; 2], SdkError> {
        LegacyBackend::gui_size(self, env)
    }

    fn effect_icon_area(&self, _env: &mut Env) -> Result<Option<[i32; 2]>, SdkError> {
        Ok(None)
    }
}

fn non_null<'local>(
    object: JObject<'local>,
    member: &'static str,
) -> Result<JObject<'local>, SdkError> {
    if object.is_null() {
        return Err(SdkError::UnexpectedNull { member });
    }

    Ok(object)
}
