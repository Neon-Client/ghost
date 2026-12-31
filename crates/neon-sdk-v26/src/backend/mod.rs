use std::sync::OnceLock;

use jni::{Env, objects::JObject};
use neon_jvm::{DetourError, DetourResult, GameClasses, Invocation, Member, field_object};
use neon_sdk::{
    Aabb, AmbientOcclusion, AppliedAccount, Backend, Bed, Block, BlockPos, BlockState, Camera,
    CrossbowProjectile, Enchantment, EntityType, EquipmentSlot, GameInfo, GameMethod, GameVersion,
    Hand, Handle, HurtTime, InboundPacketKind, Interpolation, ItemEnchantment, ItemInfo, ItemKind,
    Loader, MappingFlavor, MouseButton, Movement, OutboundPacketKind, Perspective, PotionEffect,
    Projectile, Rotation, SdkError, Size, TabEntry, TimerStep, Vec3,
};

use crate::mappings::MOJANG;

mod block;
mod chat;
mod client;
mod controls;
mod entity;
mod icon;
mod item;
mod network;
mod world;

pub struct ModernBackend {
    classes: GameClasses,
    version: GameVersion,
    loader: Loader,
    bed_predicate: OnceLock<Handle>,
}

impl ModernBackend {
    pub fn new(classes: GameClasses, version: GameVersion, loader: Loader) -> Self {
        Self {
            classes,
            version,
            loader,
            bed_predicate: OnceLock::new(),
        }
    }

    fn minecraft_local<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>, SdkError> {
        let minecraft = self
            .classes
            .call_static_object(env, &MOJANG.client.get_instance, &[])?;

        non_null(minecraft, "Minecraft")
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

impl Backend for ModernBackend {
    fn info(&self) -> GameInfo {
        GameInfo {
            version: self.version,
            mappings: MappingFlavor::Mojang,
            loader: self.loader,
        }
    }

    fn classes(&self) -> &GameClasses {
        &self.classes
    }

    fn method(&self, method: GameMethod) -> Member {
        match method {
            GameMethod::GameTick => MOJANG.client.tick,
            GameMethod::Frame => MOJANG.client.frame,

            GameMethod::BeforeHand if self.version == GameVersion::V26_2 => {
                MOJANG.render.render_item_in_hand
            }

            GameMethod::AfterHand if self.version == GameVersion::V26_2 => {
                MOJANG.render.render_level
            }

            GameMethod::BeforeHand => MOJANG.render.render_hud_3d,
            GameMethod::AfterHand => MOJANG.render.render_hud_3d,
            GameMethod::SendChatMessage => MOJANG.network.send_chat,
            GameMethod::BlockReach => MOJANG.entity.block_interaction_range,
            GameMethod::EntityReach => MOJANG.entity.entity_interaction_range,
            GameMethod::ReceivePacket => MOJANG.network.receive_packet,
            GameMethod::SendPacket => MOJANG.network.send_packet,
            GameMethod::AttackEntity => MOJANG.client.attack,
            GameMethod::AttackSlowdown => MOJANG.entity.cause_extra_knockback,
            GameMethod::SetSprinting => MOJANG.entity.living_set_sprinting,
            GameMethod::AdvanceTimer => MOJANG.render.advance_game_time,
        }
    }

    fn minecraft(&self, env: &mut Env) -> Result<Handle, SdkError> {
        ModernBackend::minecraft(self, env)
    }

    fn release_mouse(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        ModernBackend::release_mouse(self, env, minecraft)
    }

    fn has_screen(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        ModernBackend::has_screen(self, env, minecraft)
    }

    fn is_chat_open(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        ModernBackend::is_chat_open(self, env, minecraft)
    }

    fn grab_mouse(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        ModernBackend::grab_mouse(self, env, minecraft)
    }

    fn has_focus(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        ModernBackend::has_focus(self, env, minecraft)
    }

    fn mouse_sensitivity(&self, env: &mut Env, minecraft: &JObject) -> Result<f32, SdkError> {
        ModernBackend::mouse_sensitivity(self, env, minecraft)
    }

    fn perspective(&self, env: &mut Env, minecraft: &JObject) -> Result<Perspective, SdkError> {
        ModernBackend::perspective(self, env, minecraft)
    }

    fn set_perspective(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        perspective: Perspective,
    ) -> Result<(), SdkError> {
        ModernBackend::set_perspective(self, env, minecraft, perspective)
    }

    fn is_button_held(&self, env: &mut Env, button: MouseButton) -> Result<bool, SdkError> {
        ModernBackend::is_button_held(self, env, button)
    }

    fn press(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        button: MouseButton,
        down: bool,
    ) -> Result<(), SdkError> {
        ModernBackend::press(self, env, minecraft, button, down)
    }

    fn reset_attack_delay(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        ModernBackend::reset_attack_delay(self, env, minecraft)
    }

    fn break_delay(&self, env: &mut Env, minecraft: &JObject) -> Result<i32, SdkError> {
        ModernBackend::break_delay(self, env, minecraft)
    }

    fn set_break_delay(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        ticks: i32,
    ) -> Result<(), SdkError> {
        ModernBackend::set_break_delay(self, env, minecraft, ticks)
    }

    fn run_queued_packets(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        ModernBackend::run_queued_packets(self, env, minecraft)
    }

    fn click(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        button: MouseButton,
    ) -> Result<(), SdkError> {
        ModernBackend::click(self, env, minecraft, button)
    }

    fn entity_reach<'local>(
        &self,
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
        reach: &dyn Fn(&mut Env, f64) -> Result<f64, DetourError>,
    ) -> DetourResult<'local> {
        ModernBackend::entity_reach(self, env, invocation, reach)
    }

    fn translated_protocol(&self, env: &mut Env) -> Result<Option<i32>, SdkError> {
        ModernBackend::translated_protocol(self, env)
    }

    fn is_local_server(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        ModernBackend::is_local_server(self, env, minecraft)
    }

    fn tab_list(&self, env: &mut Env, minecraft: &JObject) -> Result<Vec<TabEntry>, SdkError> {
        ModernBackend::tab_list(self, env, minecraft)
    }

    fn crosshair_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        ModernBackend::crosshair_entity(self, env, minecraft)
    }

    fn crosshair_on_block(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        ModernBackend::crosshair_on_block(self, env, minecraft)
    }

    fn crosshair_block(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<BlockPos>, SdkError> {
        ModernBackend::crosshair_block(self, env, minecraft)
    }

    fn player_selected_slot(&self, env: &mut Env, player: &JObject) -> Result<i32, SdkError> {
        ModernBackend::player_selected_slot(self, env, player)
    }

    fn player_select_slot(
        &self,
        env: &mut Env,
        player: &JObject,
        slot: i32,
    ) -> Result<(), SdkError> {
        ModernBackend::player_select_slot(self, env, player, slot)
    }

    fn player_is_creative(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError> {
        ModernBackend::player_is_creative(self, env, player)
    }

    fn player_hotbar_item(
        &self,
        env: &mut Env,
        player: &JObject,
        slot: i32,
    ) -> Result<Option<Handle>, SdkError> {
        ModernBackend::player_hotbar_item(self, env, player, slot)
    }

    fn level_block_hardness(
        &self,
        env: &mut Env,
        level: &JObject,
        position: BlockPos,
    ) -> Result<f32, SdkError> {
        ModernBackend::level_block_hardness(self, env, level, position)
    }

    fn item_mining_speed(
        &self,
        env: &mut Env,
        stack: &JObject,
        level: &JObject,
        position: BlockPos,
    ) -> Result<f32, SdkError> {
        ModernBackend::item_mining_speed(self, env, stack, level, position)
    }

    fn item_enchantment_level(
        &self,
        env: &mut Env,
        stack: &JObject,
        level: &JObject,
        enchantment: Enchantment,
    ) -> Result<i32, SdkError> {
        ModernBackend::item_enchantment_level(self, env, stack, level, enchantment)
    }

    fn inbound_packet_kind(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<InboundPacketKind, SdkError> {
        ModernBackend::inbound_packet_kind(self, env, packet)
    }

    fn packet_position(
        &self,
        env: &mut Env,
        packet: &JObject,
        base: Vec3,
    ) -> Result<Option<Vec3>, SdkError> {
        ModernBackend::packet_position(self, env, packet, base)
    }

    fn packet_velocity(&self, env: &mut Env, packet: &JObject) -> Result<Option<Vec3>, SdkError> {
        ModernBackend::packet_velocity(self, env, packet)
    }

    fn packet_scale_velocity(
        &self,
        env: &mut Env,
        packet: &JObject,
        horizontal: f64,
        vertical: f64,
    ) -> Result<bool, SdkError> {
        ModernBackend::packet_scale_velocity(self, env, packet, horizontal, vertical)
    }

    fn process_packet(
        &self,
        env: &mut Env,
        connection: &JObject,
        packet: &JObject,
    ) -> Result<(), SdkError> {
        ModernBackend::process_packet(self, env, connection, packet)
    }

    fn outbound_packet_kind(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<OutboundPacketKind, SdkError> {
        ModernBackend::outbound_packet_kind(self, env, packet)
    }

    fn send_packet(
        &self,
        env: &mut Env,
        connection: &JObject,
        packet: &JObject,
    ) -> Result<(), SdkError> {
        ModernBackend::send_packet(self, env, connection, packet)
    }

    fn set_sprint_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        ModernBackend::set_sprint_key(self, env, minecraft, down)
    }

    fn press_jump_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        ModernBackend::press_jump_key(self, env, minecraft, down)
    }

    fn is_jump_key_held(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        ModernBackend::is_jump_key_held(self, env, minecraft)
    }

    fn set_sneak_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        ModernBackend::set_sneak_key(self, env, minecraft, down)
    }

    fn is_sneak_key_held(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        ModernBackend::is_sneak_key_held(self, env, minecraft)
    }

    fn camera(&self, env: &mut Env, minecraft: &JObject) -> Result<Camera, SdkError> {
        ModernBackend::camera(self, env, minecraft)
    }

    fn local_player(&self, env: &mut Env, minecraft: &JObject) -> Result<Option<Handle>, SdkError> {
        ModernBackend::local_player(self, env, minecraft)
    }

    fn level(&self, env: &mut Env, minecraft: &JObject) -> Result<Option<Handle>, SdkError> {
        ModernBackend::level(self, env, minecraft)
    }

    fn level_entities(&self, env: &mut Env, level: &JObject) -> Result<Vec<Handle>, SdkError> {
        ModernBackend::level_entities(self, env, level)
    }

    fn level_players(&self, env: &mut Env, level: &JObject) -> Result<Vec<Handle>, SdkError> {
        ModernBackend::level_players(self, env, level)
    }

    fn level_collisions(
        &self,
        env: &mut Env,
        level: &JObject,
        entity: &JObject,
        area: Aabb,
    ) -> Result<Vec<Aabb>, SdkError> {
        ModernBackend::level_collisions(self, env, level, entity, area)
    }

    fn level_friction(
        &self,
        env: &mut Env,
        level: &JObject,
        position: Vec3,
    ) -> Result<f32, SdkError> {
        ModernBackend::level_friction(self, env, level, position)
    }

    fn level_clip_blocks(
        &self,
        env: &mut Env,
        level: &JObject,
        entity: &JObject,
        from: Vec3,
        to: Vec3,
    ) -> Result<Option<Vec3>, SdkError> {
        ModernBackend::level_clip_blocks(self, env, level, entity, from, to)
    }

    fn level_is_liquid(
        &self,
        env: &mut Env,
        level: &JObject,
        position: Vec3,
    ) -> Result<bool, SdkError> {
        ModernBackend::level_is_liquid(self, env, level, position)
    }

    fn level_entity(
        &self,
        env: &mut Env,
        level: &JObject,
        id: i32,
    ) -> Result<Option<Handle>, SdkError> {
        ModernBackend::level_entity(self, env, level, id)
    }

    fn level_chunks(&self, env: &mut Env, level: &JObject) -> Result<Vec<Handle>, SdkError> {
        ModernBackend::level_chunks(self, env, level)
    }

    fn level_block_state(
        &self,
        env: &mut Env,
        level: &JObject,
        position: BlockPos,
    ) -> Result<BlockState, SdkError> {
        ModernBackend::level_block_state(self, env, level, position)
    }

    fn chunk_beds(&self, env: &mut Env, chunk: &JObject) -> Result<Vec<Bed>, SdkError> {
        ModernBackend::chunk_beds(self, env, chunk)
    }

    fn items(&self, env: &mut Env) -> Result<Vec<ItemInfo>, SdkError> {
        ModernBackend::items(self, env)
    }

    fn item_block_states(&self, env: &mut Env, id: &str) -> Result<Vec<BlockState>, SdkError> {
        ModernBackend::item_block_states(self, env, id)
    }

    fn item_icons(
        &self,
        env: &mut Env,
        ids: &[String],
    ) -> Result<Vec<Option<neon_sdk::ItemIcon>>, SdkError> {
        ModernBackend::item_icons(self, env, ids)
    }

    fn ambient_occlusion(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<AmbientOcclusion, SdkError> {
        ModernBackend::ambient_occlusion(self, env, minecraft)
    }

    fn set_ambient_occlusion(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        mode: AmbientOcclusion,
    ) -> Result<(), SdkError> {
        ModernBackend::set_ambient_occlusion(self, env, minecraft, mode)
    }

    fn reload_chunks(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        ModernBackend::reload_chunks(self, env, minecraft)
    }

    fn block(&self, env: &mut Env, state: BlockState) -> Result<Block, SdkError> {
        ModernBackend::block(self, env, state)
    }

    fn block_item(&self, env: &mut Env, state: BlockState) -> Result<Handle, SdkError> {
        ModernBackend::block_item(self, env, state)
    }

    fn entity_id(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError> {
        ModernBackend::entity_id(self, env, entity)
    }

    fn entity_server_position(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError> {
        ModernBackend::entity_server_position(self, env, entity)
    }

    fn entity_is_alive(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        ModernBackend::entity_is_alive(self, env, entity)
    }

    fn entity_is_living(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        ModernBackend::entity_is_living(self, env, entity)
    }

    fn entity_is_local_authoritative(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError> {
        ModernBackend::entity_is_local_authoritative(self, env, entity)
    }

    fn entity_is_spectator(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        ModernBackend::entity_is_spectator(self, env, entity)
    }

    fn entity_is_invisible(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        ModernBackend::entity_is_invisible(self, env, entity)
    }

    fn entity_is_teammate(
        &self,
        env: &mut Env,
        entity: &JObject,
        other: &JObject,
    ) -> Result<bool, SdkError> {
        ModernBackend::entity_is_teammate(self, env, entity, other)
    }

    fn living_hurt_time(&self, env: &mut Env, entity: &JObject) -> Result<HurtTime, SdkError> {
        ModernBackend::living_hurt_time(self, env, entity)
    }

    fn player_is_moving(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError> {
        ModernBackend::player_is_moving(self, env, player)
    }

    fn player_attack_cooldown(&self, env: &mut Env, player: &JObject) -> Result<f32, SdkError> {
        ModernBackend::player_attack_cooldown(self, env, player)
    }

    fn player_knockback_strength(&self, env: &mut Env, player: &JObject) -> Result<f32, SdkError> {
        ModernBackend::player_knockback_strength(self, env, player)
    }

    fn player_attribute_reach(&self, env: &mut Env, player: &JObject) -> Result<f64, SdkError> {
        ModernBackend::player_attribute_reach(self, env, player)
    }

    fn player_is_using_item(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError> {
        ModernBackend::player_is_using_item(self, env, player)
    }

    fn player_item_use_remaining(&self, env: &mut Env, player: &JObject) -> Result<i32, SdkError> {
        ModernBackend::player_item_use_remaining(self, env, player)
    }

    fn player_held_item(
        &self,
        env: &mut Env,
        player: &JObject,
        hand: Hand,
    ) -> Result<Option<Handle>, SdkError> {
        ModernBackend::player_held_item(self, env, player, hand)
    }

    fn item_kind(&self, env: &mut Env, stack: &JObject) -> Result<ItemKind, SdkError> {
        ModernBackend::item_kind(self, env, stack)
    }

    fn item_use_duration(
        &self,
        env: &mut Env,
        stack: &JObject,
        user: &JObject,
    ) -> Result<i32, SdkError> {
        ModernBackend::item_use_duration(self, env, stack, user)
    }

    fn item_crossbow_projectile(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Option<CrossbowProjectile>, SdkError> {
        ModernBackend::item_crossbow_projectile(self, env, stack)
    }

    fn player_inherited_motion(&self, env: &mut Env, player: &JObject) -> Result<Vec3, SdkError> {
        ModernBackend::player_inherited_motion(self, env, player)
    }

    fn player_unbobbed_eye_position(
        &self,
        env: &mut Env,
        player: &JObject,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError> {
        ModernBackend::player_unbobbed_eye_position(self, env, player, partial_tick)
    }

    fn player_movement(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<Option<Movement>, SdkError> {
        ModernBackend::player_movement(self, env, player)
    }

    fn player_was_sprinting(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError> {
        ModernBackend::player_was_sprinting(self, env, player)
    }

    fn player_set_jump_delay(
        &self,
        env: &mut Env,
        player: &JObject,
        ticks: i32,
    ) -> Result<(), SdkError> {
        ModernBackend::player_set_jump_delay(self, env, player, ticks)
    }

    fn player_send_attack_and_swing(
        &self,
        env: &mut Env,
        player: &JObject,
        target: &JObject,
    ) -> Result<(), SdkError> {
        ModernBackend::player_send_attack_and_swing(self, env, player, target)
    }

    fn player_send_swing(&self, env: &mut Env, player: &JObject) -> Result<(), SdkError> {
        ModernBackend::player_send_swing(self, env, player)
    }

    fn attack_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
        target: &JObject,
    ) -> Result<(), SdkError> {
        ModernBackend::attack_entity(self, env, minecraft, player, target)
    }

    fn entity_bounding_box(&self, env: &mut Env, entity: &JObject) -> Result<Aabb, SdkError> {
        ModernBackend::entity_bounding_box(self, env, entity)
    }

    fn entity_previous_position(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError> {
        ModernBackend::entity_previous_position(self, env, entity)
    }

    fn entity_velocity(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError> {
        ModernBackend::entity_velocity(self, env, entity)
    }

    fn entity_set_velocity(
        &self,
        env: &mut Env,
        entity: &JObject,
        velocity: Vec3,
    ) -> Result<(), SdkError> {
        ModernBackend::entity_set_velocity(self, env, entity, velocity)
    }

    fn entity_eye_height(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError> {
        ModernBackend::entity_eye_height(self, env, entity)
    }

    fn entity_is_sprinting(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        ModernBackend::entity_is_sprinting(self, env, entity)
    }

    fn entity_set_sprinting(
        &self,
        env: &mut Env,
        entity: &JObject,
        sprinting: bool,
    ) -> Result<(), SdkError> {
        ModernBackend::entity_set_sprinting(self, env, entity, sprinting)
    }

    fn entity_ticks_existed(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError> {
        ModernBackend::entity_ticks_existed(self, env, entity)
    }

    fn entity_is_on_fire(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        ModernBackend::entity_is_on_fire(self, env, entity)
    }

    fn entity_is_in_liquid(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        ModernBackend::entity_is_in_liquid(self, env, entity)
    }

    fn entity_is_on_climbable(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        ModernBackend::entity_is_on_climbable(self, env, entity)
    }

    fn advance_timer<'local>(
        &self,
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
        advance: &dyn Fn(&mut Env, TimerStep) -> Result<TimerStep, DetourError>,
    ) -> DetourResult<'local> {
        ModernBackend::advance_timer(self, env, invocation, advance)
    }

    fn entity_interpolation(
        &self,
        env: &mut Env,
        entity: &JObject,
        ticks: usize,
    ) -> Result<Interpolation, SdkError> {
        ModernBackend::entity_interpolation(self, env, entity, ticks)
    }

    fn entity_is_remote_player(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        ModernBackend::entity_is_remote_player(self, env, entity)
    }

    fn entity_position(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError> {
        ModernBackend::entity_position(self, env, entity)
    }

    fn entity_interpolated_position(
        &self,
        env: &mut Env,
        entity: &JObject,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError> {
        ModernBackend::entity_interpolated_position(self, env, entity, partial_tick)
    }

    fn entity_size(&self, env: &mut Env, entity: &JObject) -> Result<Size, SdkError> {
        ModernBackend::entity_size(self, env, entity)
    }

    fn entity_rotation(&self, env: &mut Env, entity: &JObject) -> Result<Rotation, SdkError> {
        ModernBackend::entity_rotation(self, env, entity)
    }

    fn entity_turn(
        &self,
        env: &mut Env,
        entity: &JObject,
        delta_yaw: f32,
        delta_pitch: f32,
    ) -> Result<(), SdkError> {
        ModernBackend::entity_turn(self, env, entity, delta_yaw, delta_pitch)
    }

    fn entity_on_ground(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError> {
        ModernBackend::entity_on_ground(self, env, entity)
    }

    fn entity_name(&self, env: &mut Env, entity: &JObject) -> Result<String, SdkError> {
        ModernBackend::entity_name(self, env, entity)
    }

    fn entity_display_name(&self, env: &mut Env, entity: &JObject) -> Result<String, SdkError> {
        ModernBackend::entity_display_name(self, env, entity)
    }

    fn entity_type(&self, env: &mut Env, entity: &JObject) -> Result<EntityType, SdkError> {
        ModernBackend::entity_type(self, env, entity)
    }

    fn entity_projectile(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Option<Projectile>, SdkError> {
        ModernBackend::entity_projectile(self, env, entity)
    }

    fn entity_projectile_item(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        ModernBackend::entity_projectile_item(self, env, entity)
    }

    fn living_health(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError> {
        ModernBackend::living_health(self, env, entity)
    }

    fn living_max_health(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError> {
        ModernBackend::living_max_health(self, env, entity)
    }

    fn living_armor(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError> {
        ModernBackend::living_armor(self, env, entity)
    }

    fn living_equipment(
        &self,
        env: &mut Env,
        entity: &JObject,
        slot: EquipmentSlot,
    ) -> Result<Option<Handle>, SdkError> {
        ModernBackend::living_equipment(self, env, entity, slot)
    }

    fn item_count(&self, env: &mut Env, stack: &JObject) -> Result<i32, SdkError> {
        ModernBackend::item_count(self, env, stack)
    }

    fn item_durability(&self, env: &mut Env, stack: &JObject) -> Result<Option<f32>, SdkError> {
        ModernBackend::item_durability(self, env, stack)
    }

    fn item_potion_effects(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Vec<PotionEffect>, SdkError> {
        ModernBackend::item_potion_effects(self, env, stack)
    }

    fn is_shift_held(&self, env: &mut Env) -> Result<bool, SdkError> {
        ModernBackend::is_shift_held(self, env)
    }

    fn is_inventory_open(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        ModernBackend::is_inventory_open(self, env, minecraft)
    }

    fn is_container_open(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        ModernBackend::is_container_open(self, env, minecraft)
    }

    fn open_inventory(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
    ) -> Result<(), SdkError> {
        ModernBackend::open_inventory(self, env, minecraft, player)
    }

    fn close_container(&self, env: &mut Env, player: &JObject) -> Result<(), SdkError> {
        ModernBackend::close_container(self, env, player)
    }

    fn hovered_slot(&self, env: &mut Env, minecraft: &JObject) -> Result<Option<i32>, SdkError> {
        ModernBackend::hovered_slot(self, env, minecraft)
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
        ModernBackend::click_slot(self, env, minecraft, player, slot, button, quick_move)
    }

    fn item_enchantments(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Vec<ItemEnchantment>, SdkError> {
        ModernBackend::item_enchantments(self, env, stack)
    }

    fn player_skin(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<Option<neon_sdk::SkinImage>, SdkError> {
        ModernBackend::player_skin(self, env, player)
    }

    fn send_chat(&self, env: &mut Env, message: &str) -> Result<(), SdkError> {
        ModernBackend::send_chat(self, env, message)
    }

    fn display_client_message(&self, env: &mut Env, message: &str) -> Result<(), SdkError> {
        ModernBackend::display_client_message(self, env, message)
    }

    fn apply_account(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        account: &AppliedAccount,
    ) -> Result<(), SdkError> {
        ModernBackend::apply_account(self, env, minecraft, account)
    }

    fn install_player_hooks(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install(env, &self.classes)
    }

    fn install_nametag_filter(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_nametag_filter(env, &self.classes)
    }

    fn install_entity_highlight(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::highlight::install(env, &self.classes, self.version)
    }

    fn install_legacy_raytrace(&self, env: &mut Env) -> Result<(), SdkError> {
        ModernBackend::install_legacy_raytrace(self, env)
    }

    fn install_velocity_hook(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_velocity_hook(env, &self.classes)
    }

    fn install_camera_hooks(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_camera_hooks(env, &self.classes, self.version)
    }

    fn install_freecam_hooks(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_freecam_hooks(env, &self.classes)
    }

    fn create_camera_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
    ) -> Result<Handle, SdkError> {
        ModernBackend::create_camera_entity(self, env, minecraft, player)
    }

    fn set_view_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        entity: &JObject,
    ) -> Result<(), SdkError> {
        ModernBackend::set_view_entity(self, env, minecraft, entity)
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
        ModernBackend::entity_set_view_state(
            self,
            env,
            entity,
            previous,
            current,
            previous_rotation,
            rotation,
        )
    }

    fn install_hud_item_renderer(&self, env: &mut Env) -> Result<(), SdkError> {
        ModernBackend::install_hud_item_renderer(self, env)
    }

    fn install_block_filter(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_block_filter(env, &self.classes)
    }

    fn install_full_bright(&self, env: &mut Env) -> Result<(), SdkError> {
        crate::hooks::install_full_bright(env, &self.classes)
    }

    fn render_hud_items(&self, _env: &mut Env) -> Result<(), SdkError> {
        Ok(())
    }

    fn gui_size(&self, env: &mut Env) -> Result<[i32; 2], SdkError> {
        ModernBackend::gui_size(self, env)
    }

    fn effect_icon_area(&self, env: &mut Env) -> Result<Option<[i32; 2]>, SdkError> {
        ModernBackend::effect_icon_area(self, env)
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
