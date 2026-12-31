use jni::{Env, objects::JObject};
use neon_jvm::{DetourError, DetourResult, GameClasses, Invocation, Member};

use crate::{
    Aabb, AmbientOcclusion, AppliedAccount, Bed, Block, BlockPos, BlockState, Camera,
    CrossbowProjectile, Enchantment, EntityType, EquipmentSlot, GameInfo, GameMethod, Hand, Handle,
    HurtTime, InboundPacketKind, Interpolation, ItemEnchantment, ItemIcon, ItemInfo, ItemKind,
    MouseButton, Movement, OutboundPacketKind, Perspective, PotionEffect, Projectile, Rotation,
    SdkError, Size, SkinImage, TabEntry, TimerStep, Vec3,
};

pub trait Backend: Send + Sync {
    fn info(&self) -> GameInfo;

    fn classes(&self) -> &GameClasses;

    fn method(&self, method: GameMethod) -> Member;

    fn minecraft(&self, env: &mut Env) -> Result<Handle, SdkError>;

    fn release_mouse(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError>;

    fn has_screen(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError>;

    fn is_chat_open(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError>;

    fn grab_mouse(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError>;

    fn has_focus(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError>;

    fn mouse_sensitivity(&self, env: &mut Env, minecraft: &JObject) -> Result<f32, SdkError>;

    fn perspective(&self, env: &mut Env, minecraft: &JObject) -> Result<Perspective, SdkError>;

    fn set_perspective(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        perspective: Perspective,
    ) -> Result<(), SdkError>;

    fn is_button_held(&self, env: &mut Env, button: MouseButton) -> Result<bool, SdkError>;

    fn press(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        button: MouseButton,
        down: bool,
    ) -> Result<(), SdkError>;

    fn reset_attack_delay(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError>;

    fn break_delay(&self, env: &mut Env, minecraft: &JObject) -> Result<i32, SdkError>;

    fn set_break_delay(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        ticks: i32,
    ) -> Result<(), SdkError>;

    fn run_queued_packets(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError>;

    fn click(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        button: MouseButton,
    ) -> Result<(), SdkError>;

    fn entity_reach<'local>(
        &self,
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
        reach: &dyn Fn(&mut Env, f64) -> Result<f64, DetourError>,
    ) -> DetourResult<'local>;

    fn translated_protocol(&self, env: &mut Env) -> Result<Option<i32>, SdkError>;

    fn is_local_server(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError>;

    fn tab_list(&self, env: &mut Env, minecraft: &JObject) -> Result<Vec<TabEntry>, SdkError>;

    fn crosshair_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<Handle>, SdkError>;

    fn crosshair_on_block(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError>;

    fn crosshair_block(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<BlockPos>, SdkError>;

    fn player_selected_slot(&self, env: &mut Env, player: &JObject) -> Result<i32, SdkError>;

    fn player_select_slot(
        &self,
        env: &mut Env,
        player: &JObject,
        slot: i32,
    ) -> Result<(), SdkError>;

    fn player_is_creative(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError>;

    fn player_hotbar_item(
        &self,
        env: &mut Env,
        player: &JObject,
        slot: i32,
    ) -> Result<Option<Handle>, SdkError>;

    fn level_block_hardness(
        &self,
        env: &mut Env,
        level: &JObject,
        position: BlockPos,
    ) -> Result<f32, SdkError>;

    fn item_mining_speed(
        &self,
        env: &mut Env,
        stack: &JObject,
        level: &JObject,
        position: BlockPos,
    ) -> Result<f32, SdkError>;

    fn item_enchantment_level(
        &self,
        env: &mut Env,
        stack: &JObject,
        level: &JObject,
        enchantment: Enchantment,
    ) -> Result<i32, SdkError>;

    fn inbound_packet_kind(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<InboundPacketKind, SdkError>;

    fn packet_position(
        &self,
        env: &mut Env,
        packet: &JObject,
        base: Vec3,
    ) -> Result<Option<Vec3>, SdkError>;

    fn packet_velocity(&self, env: &mut Env, packet: &JObject) -> Result<Option<Vec3>, SdkError>;

    fn packet_scale_velocity(
        &self,
        env: &mut Env,
        packet: &JObject,
        horizontal: f64,
        vertical: f64,
    ) -> Result<bool, SdkError>;

    fn process_packet(
        &self,
        env: &mut Env,
        connection: &JObject,
        packet: &JObject,
    ) -> Result<(), SdkError>;

    fn outbound_packet_kind(
        &self,
        env: &mut Env,
        packet: &JObject,
    ) -> Result<OutboundPacketKind, SdkError>;

    fn send_packet(
        &self,
        env: &mut Env,
        connection: &JObject,
        packet: &JObject,
    ) -> Result<(), SdkError>;

    fn set_sprint_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError>;

    fn press_jump_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError>;

    fn is_jump_key_held(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError>;

    fn set_sneak_key(&self, env: &mut Env, minecraft: &JObject, down: bool)
    -> Result<(), SdkError>;

    fn is_sneak_key_held(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError>;

    fn camera(&self, env: &mut Env, minecraft: &JObject) -> Result<Camera, SdkError>;

    fn local_player(&self, env: &mut Env, minecraft: &JObject) -> Result<Option<Handle>, SdkError>;

    fn level(&self, env: &mut Env, minecraft: &JObject) -> Result<Option<Handle>, SdkError>;

    fn level_entities(&self, env: &mut Env, level: &JObject) -> Result<Vec<Handle>, SdkError>;

    fn level_players(&self, env: &mut Env, level: &JObject) -> Result<Vec<Handle>, SdkError>;

    fn level_collisions(
        &self,
        env: &mut Env,
        level: &JObject,
        entity: &JObject,
        area: Aabb,
    ) -> Result<Vec<Aabb>, SdkError>;

    fn level_friction(
        &self,
        env: &mut Env,
        level: &JObject,
        position: Vec3,
    ) -> Result<f32, SdkError>;

    fn level_clip_blocks(
        &self,
        env: &mut Env,
        level: &JObject,
        entity: &JObject,
        from: Vec3,
        to: Vec3,
    ) -> Result<Option<Vec3>, SdkError>;

    fn level_is_liquid(
        &self,
        env: &mut Env,
        level: &JObject,
        position: Vec3,
    ) -> Result<bool, SdkError>;

    fn level_entity(
        &self,
        env: &mut Env,
        level: &JObject,
        id: i32,
    ) -> Result<Option<Handle>, SdkError>;

    fn level_chunks(&self, env: &mut Env, level: &JObject) -> Result<Vec<Handle>, SdkError>;

    fn level_block_state(
        &self,
        env: &mut Env,
        level: &JObject,
        position: BlockPos,
    ) -> Result<BlockState, SdkError>;

    fn chunk_beds(&self, env: &mut Env, chunk: &JObject) -> Result<Vec<Bed>, SdkError>;

    fn items(&self, env: &mut Env) -> Result<Vec<ItemInfo>, SdkError>;

    fn item_block_states(&self, env: &mut Env, id: &str) -> Result<Vec<BlockState>, SdkError>;

    fn item_icons(&self, env: &mut Env, ids: &[String]) -> Result<Vec<Option<ItemIcon>>, SdkError>;

    fn ambient_occlusion(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<AmbientOcclusion, SdkError>;

    fn set_ambient_occlusion(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        mode: AmbientOcclusion,
    ) -> Result<(), SdkError>;

    fn reload_chunks(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError>;

    fn block(&self, env: &mut Env, state: BlockState) -> Result<Block, SdkError>;

    fn block_item(&self, env: &mut Env, state: BlockState) -> Result<Handle, SdkError>;

    fn entity_id(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError>;

    fn entity_server_position(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError>;

    fn entity_is_alive(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError>;

    fn entity_is_living(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError>;

    fn entity_is_local_authoritative(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<bool, SdkError>;

    fn entity_is_spectator(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError>;

    fn entity_is_invisible(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError>;

    fn entity_is_teammate(
        &self,
        env: &mut Env,
        entity: &JObject,
        other: &JObject,
    ) -> Result<bool, SdkError>;

    fn living_hurt_time(&self, env: &mut Env, entity: &JObject) -> Result<HurtTime, SdkError>;

    fn player_is_moving(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError>;

    fn player_attack_cooldown(&self, env: &mut Env, player: &JObject) -> Result<f32, SdkError>;

    fn player_knockback_strength(&self, env: &mut Env, player: &JObject) -> Result<f32, SdkError>;

    fn player_attribute_reach(&self, env: &mut Env, player: &JObject) -> Result<f64, SdkError>;

    fn player_is_using_item(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError>;

    fn player_item_use_remaining(&self, env: &mut Env, player: &JObject) -> Result<i32, SdkError>;

    fn player_held_item(
        &self,
        env: &mut Env,
        player: &JObject,
        hand: Hand,
    ) -> Result<Option<Handle>, SdkError>;

    fn item_kind(&self, env: &mut Env, stack: &JObject) -> Result<ItemKind, SdkError>;

    fn item_use_duration(
        &self,
        env: &mut Env,
        stack: &JObject,
        user: &JObject,
    ) -> Result<i32, SdkError>;

    fn item_crossbow_projectile(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Option<CrossbowProjectile>, SdkError>;

    fn player_inherited_motion(&self, env: &mut Env, player: &JObject) -> Result<Vec3, SdkError>;

    fn player_unbobbed_eye_position(
        &self,
        env: &mut Env,
        player: &JObject,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError>;

    fn player_movement(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<Option<Movement>, SdkError>;

    fn player_was_sprinting(&self, env: &mut Env, player: &JObject) -> Result<bool, SdkError>;

    fn player_set_jump_delay(
        &self,
        env: &mut Env,
        player: &JObject,
        ticks: i32,
    ) -> Result<(), SdkError>;

    fn player_send_attack_and_swing(
        &self,
        env: &mut Env,
        player: &JObject,
        target: &JObject,
    ) -> Result<(), SdkError>;

    fn player_send_swing(&self, env: &mut Env, player: &JObject) -> Result<(), SdkError>;

    fn attack_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
        target: &JObject,
    ) -> Result<(), SdkError>;

    fn entity_bounding_box(&self, env: &mut Env, entity: &JObject) -> Result<Aabb, SdkError>;

    fn entity_previous_position(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError>;

    fn entity_velocity(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError>;

    fn entity_set_velocity(
        &self,
        env: &mut Env,
        entity: &JObject,
        velocity: Vec3,
    ) -> Result<(), SdkError>;

    fn entity_eye_height(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError>;

    fn entity_is_sprinting(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError>;

    fn entity_set_sprinting(
        &self,
        env: &mut Env,
        entity: &JObject,
        sprinting: bool,
    ) -> Result<(), SdkError>;

    fn entity_ticks_existed(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError>;

    fn entity_is_on_fire(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError>;

    fn entity_is_in_liquid(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError>;

    fn entity_is_on_climbable(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError>;

    fn advance_timer<'local>(
        &self,
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
        advance: &dyn Fn(&mut Env, TimerStep) -> Result<TimerStep, DetourError>,
    ) -> DetourResult<'local>;

    fn entity_interpolation(
        &self,
        env: &mut Env,
        entity: &JObject,
        ticks: usize,
    ) -> Result<Interpolation, SdkError>;

    fn entity_is_remote_player(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError>;

    fn entity_position(&self, env: &mut Env, entity: &JObject) -> Result<Vec3, SdkError>;

    fn entity_interpolated_position(
        &self,
        env: &mut Env,
        entity: &JObject,
        partial_tick: f32,
    ) -> Result<Vec3, SdkError>;

    fn entity_size(&self, env: &mut Env, entity: &JObject) -> Result<Size, SdkError>;

    fn entity_rotation(&self, env: &mut Env, entity: &JObject) -> Result<Rotation, SdkError>;

    fn entity_turn(
        &self,
        env: &mut Env,
        entity: &JObject,
        delta_yaw: f32,
        delta_pitch: f32,
    ) -> Result<(), SdkError>;

    fn entity_on_ground(&self, env: &mut Env, entity: &JObject) -> Result<bool, SdkError>;

    fn entity_name(&self, env: &mut Env, entity: &JObject) -> Result<String, SdkError>;

    fn entity_display_name(&self, env: &mut Env, entity: &JObject) -> Result<String, SdkError>;

    fn entity_type(&self, env: &mut Env, entity: &JObject) -> Result<EntityType, SdkError>;

    fn entity_projectile(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Option<Projectile>, SdkError>;

    fn entity_projectile_item(
        &self,
        env: &mut Env,
        entity: &JObject,
    ) -> Result<Option<Handle>, SdkError>;

    fn living_health(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError>;

    fn living_max_health(&self, env: &mut Env, entity: &JObject) -> Result<f32, SdkError>;

    fn living_armor(&self, env: &mut Env, entity: &JObject) -> Result<i32, SdkError>;

    fn living_equipment(
        &self,
        env: &mut Env,
        entity: &JObject,
        slot: EquipmentSlot,
    ) -> Result<Option<Handle>, SdkError>;

    fn item_count(&self, env: &mut Env, stack: &JObject) -> Result<i32, SdkError>;

    fn item_durability(&self, env: &mut Env, stack: &JObject) -> Result<Option<f32>, SdkError>;

    fn item_potion_effects(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Vec<PotionEffect>, SdkError>;

    fn is_shift_held(&self, env: &mut Env) -> Result<bool, SdkError>;

    fn is_inventory_open(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError>;

    fn is_container_open(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError>;

    fn open_inventory(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
    ) -> Result<(), SdkError>;

    fn close_container(&self, env: &mut Env, player: &JObject) -> Result<(), SdkError>;

    fn hovered_slot(&self, env: &mut Env, minecraft: &JObject) -> Result<Option<i32>, SdkError>;

    fn click_slot(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
        slot: i32,
        button: i32,
        quick_move: bool,
    ) -> Result<(), SdkError>;

    fn item_enchantments(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Vec<ItemEnchantment>, SdkError>;

    fn player_skin(&self, env: &mut Env, player: &JObject) -> Result<Option<SkinImage>, SdkError>;

    fn send_chat(&self, env: &mut Env, message: &str) -> Result<(), SdkError>;

    fn display_client_message(&self, env: &mut Env, message: &str) -> Result<(), SdkError>;

    fn apply_account(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        account: &AppliedAccount,
    ) -> Result<(), SdkError>;

    fn install_player_hooks(&self, env: &mut Env) -> Result<(), SdkError>;

    fn install_nametag_filter(&self, env: &mut Env) -> Result<(), SdkError>;

    fn install_entity_highlight(&self, env: &mut Env) -> Result<(), SdkError>;

    fn install_legacy_raytrace(&self, env: &mut Env) -> Result<(), SdkError>;

    fn install_velocity_hook(&self, env: &mut Env) -> Result<(), SdkError>;

    fn install_camera_hooks(&self, env: &mut Env) -> Result<(), SdkError>;

    fn install_freecam_hooks(&self, env: &mut Env) -> Result<(), SdkError>;

    fn create_camera_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
    ) -> Result<Handle, SdkError>;

    fn set_view_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        entity: &JObject,
    ) -> Result<(), SdkError>;

    fn entity_set_view_state(
        &self,
        env: &mut Env,
        entity: &JObject,
        previous: Vec3,
        current: Vec3,
        previous_rotation: Rotation,
        rotation: Rotation,
    ) -> Result<(), SdkError>;

    fn install_hud_item_renderer(&self, env: &mut Env) -> Result<(), SdkError>;

    fn install_block_filter(&self, env: &mut Env) -> Result<(), SdkError>;

    fn install_full_bright(&self, env: &mut Env) -> Result<(), SdkError>;

    fn render_hud_items(&self, env: &mut Env) -> Result<(), SdkError>;

    fn gui_size(&self, env: &mut Env) -> Result<[i32; 2], SdkError>;

    fn effect_icon_area(&self, env: &mut Env) -> Result<Option<[i32; 2]>, SdkError>;
}
