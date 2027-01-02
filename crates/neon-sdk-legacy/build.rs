use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env, fs,
    path::Path,
};

#[derive(Clone, Copy)]
enum Wanted {
    Field(&'static str, &'static str),
    Method(&'static str),
    Overload(&'static str, &'static str),
    Ctor(&'static str),
}

#[derive(Clone, Copy)]
enum Naming {
    Notch,
    Srg,
    Mcp,
    Calamus,
}

type Overload = (String, String, String);

struct MemberSpec {
    owner: String,
    name: String,
    descriptor: String,
}

struct VersionSpec {
    dir: &'static str,
    prefix: &'static str,
    namings: &'static [(&'static str, Naming)],
    members: &'static [(&'static str, &'static str, Wanted)],
    optional_members: &'static [(&'static str, Option<(&'static str, Wanted)>)],
    passive_packets: &'static [&'static str],
    mask_hooks: &'static [(&'static str, Wanted)],
    glint_hooks: &'static [(&'static str, Wanted)],
}

#[derive(Default)]
struct Parsed {
    classes: HashMap<String, String>,
    fields: HashMap<(String, String), (String, String)>,
    methods: HashMap<(String, String), Vec<Overload>>,
    mcp_fields: HashMap<String, String>,
    mcp_methods: HashMap<String, String>,
    calamus: Calamus,
}

#[derive(Default)]
struct Calamus {
    classes: HashMap<String, String>,
    fields: HashMap<ObfMember, String>,
    methods: HashMap<ObfMember, String>,
}

#[derive(Hash, PartialEq, Eq)]
struct ObfMember {
    owner: String,
    name: String,
    descriptor: String,
}

const COMMON_CLASSES: &[(&str, &str)] = &[
    ("chat_screen_class", "net/minecraft/client/gui/GuiChat"),
    ("player_class", "net/minecraft/entity/player/EntityPlayer"),
    (
        "fish_hook_class",
        "net/minecraft/entity/projectile/EntityFishHook",
    ),
    (
        "lightning_bolt_class",
        "net/minecraft/entity/effect/EntityLightningBolt",
    ),
    ("living_class", "net/minecraft/entity/EntityLivingBase"),
    ("gui_chat_class", "net/minecraft/client/gui/GuiChat"),
    (
        "gui_container_class",
        "net/minecraft/client/gui/inventory/GuiContainer",
    ),
    (
        "gui_inventory_class",
        "net/minecraft/client/gui/inventory/GuiInventory",
    ),
    (
        "item_frame_class",
        "net/minecraft/entity/item/EntityItemFrame",
    ),
    (
        "join_packet",
        "net/minecraft/network/play/server/S01PacketJoinGame",
    ),
    (
        "respawn_packet",
        "net/minecraft/network/play/server/S07PacketRespawn",
    ),
    (
        "transaction_packet",
        "net/minecraft/network/play/server/S32PacketConfirmTransaction",
    ),
    (
        "position_packet",
        "net/minecraft/network/play/server/S08PacketPlayerPosLook",
    ),
    (
        "velocity_packet",
        "net/minecraft/network/play/server/S12PacketEntityVelocity",
    ),
    (
        "explosion_packet",
        "net/minecraft/network/play/server/S27PacketExplosion",
    ),
    (
        "move_packet",
        "net/minecraft/network/play/server/S14PacketEntity",
    ),
    (
        "rel_move_packet",
        "net/minecraft/network/play/server/S14PacketEntity$S15PacketEntityRelMove",
    ),
    (
        "look_move_packet",
        "net/minecraft/network/play/server/S14PacketEntity$S17PacketEntityLookMove",
    ),
    (
        "teleport_packet",
        "net/minecraft/network/play/server/S18PacketEntityTeleport",
    ),
    (
        "destroy_packet",
        "net/minecraft/network/play/server/S13PacketDestroyEntities",
    ),
    (
        "other_player_class",
        "net/minecraft/client/entity/EntityOtherPlayerMP",
    ),
    (
        "player_packet",
        "net/minecraft/network/play/client/C03PacketPlayer",
    ),
    (
        "player_action_packet",
        "net/minecraft/network/play/client/C0BPacketEntityAction",
    ),
    (
        "player_digging_packet",
        "net/minecraft/network/play/client/C07PacketPlayerDigging",
    ),
    (
        "use_item_packet",
        "net/minecraft/network/play/client/C08PacketPlayerBlockPlacement",
    ),
    ("item_sword_class", "net/minecraft/item/ItemSword"),
    ("arrow_class", "net/minecraft/entity/projectile/EntityArrow"),
    (
        "throwable_class",
        "net/minecraft/entity/projectile/EntityThrowable",
    ),
    (
        "ender_pearl_class",
        "net/minecraft/entity/item/EntityEnderPearl",
    ),
    (
        "exp_bottle_class",
        "net/minecraft/entity/item/EntityExpBottle",
    ),
    (
        "potion_entity_class",
        "net/minecraft/entity/projectile/EntityPotion",
    ),
    ("item_bow_class", "net/minecraft/item/ItemBow"),
    ("item_potion_class", "net/minecraft/item/ItemPotion"),
    ("item_snowball_class", "net/minecraft/item/ItemSnowball"),
    ("item_egg_class", "net/minecraft/item/ItemEgg"),
    (
        "item_ender_pearl_class",
        "net/minecraft/item/ItemEnderPearl",
    ),
    ("item_exp_bottle_class", "net/minecraft/item/ItemExpBottle"),
    (
        "snowball_class",
        "net/minecraft/entity/projectile/EntitySnowball",
    ),
    ("egg_class", "net/minecraft/entity/projectile/EntityEgg"),
];

const PASSIVE_PACKETS_1_8_9: &[&str] = &[
    "net/minecraft/network/play/server/S45PacketTitle",
    "net/minecraft/network/play/server/S29PacketSoundEffect",
    "net/minecraft/network/play/server/S02PacketChat",
    "net/minecraft/network/play/server/S47PacketPlayerListHeaderFooter",
    "net/minecraft/network/play/server/S38PacketPlayerListItem",
    "net/minecraft/network/play/server/S2EPacketCloseWindow",
    "net/minecraft/network/play/server/S03PacketTimeUpdate",
    "net/minecraft/network/play/server/S21PacketChunkData",
    "net/minecraft/network/play/server/S26PacketMapChunkBulk",
    "net/minecraft/network/play/server/S22PacketMultiBlockChange",
    "net/minecraft/network/play/server/S42PacketCombatEvent",
    "net/minecraft/network/play/server/S19PacketEntityStatus",
];

const PASSIVE_PACKETS_1_7_10: &[&str] = &[
    "net/minecraft/network/play/server/S29PacketSoundEffect",
    "net/minecraft/network/play/server/S02PacketChat",
    "net/minecraft/network/play/server/S38PacketPlayerListItem",
    "net/minecraft/network/play/server/S2EPacketCloseWindow",
    "net/minecraft/network/play/server/S03PacketTimeUpdate",
    "net/minecraft/network/play/server/S21PacketChunkData",
    "net/minecraft/network/play/server/S26PacketMapChunkBulk",
    "net/minecraft/network/play/server/S22PacketMultiBlockChange",
    "net/minecraft/network/play/server/S19PacketEntityStatus",
];

const COMMON_MEMBERS: &[(&str, &str, Wanted)] = &[
    (
        "inventory",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Field("inventory", "Lnet/minecraft/entity/player/InventoryPlayer;"),
    ),
    (
        "current_item",
        "net/minecraft/entity/player/InventoryPlayer",
        Wanted::Field("currentItem", "I"),
    ),
    (
        "main_inventory",
        "net/minecraft/entity/player/InventoryPlayer",
        Wanted::Field("mainInventory", "[Lnet/minecraft/item/ItemStack;"),
    ),
    (
        "is_creative_mode",
        "net/minecraft/entity/player/PlayerCapabilities",
        Wanted::Field("isCreativeMode", "Z"),
    ),
    (
        "stack_strength",
        "net/minecraft/item/ItemStack",
        Wanted::Method("getStrVsBlock"),
    ),
    (
        "block_hardness",
        "net/minecraft/block/Block",
        Wanted::Method("getBlockHardness"),
    ),
    (
        "enchantment_level",
        "net/minecraft/enchantment/EnchantmentHelper",
        Wanted::Method("getEnchantmentLevel"),
    ),
    (
        "new_other_player",
        "net/minecraft/client/entity/EntityOtherPlayerMP",
        Wanted::Ctor("(Lnet/minecraft/world/World;Lcom/mojang/authlib/GameProfile;)V"),
    ),
    (
        "player_game_profile",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Method("getGameProfile"),
    ),
    (
        "prev_pos_x",
        "net/minecraft/entity/Entity",
        Wanted::Field("prevPosX", "D"),
    ),
    (
        "prev_pos_y",
        "net/minecraft/entity/Entity",
        Wanted::Field("prevPosY", "D"),
    ),
    (
        "prev_pos_z",
        "net/minecraft/entity/Entity",
        Wanted::Field("prevPosZ", "D"),
    ),
    (
        "rotation_yaw_head",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("rotationYawHead", "F"),
    ),
    (
        "prev_rotation_yaw_head",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("prevRotationYawHead", "F"),
    ),
    (
        "send_click_block",
        "net/minecraft/client/Minecraft",
        Wanted::Method("sendClickBlockToController"),
    ),
    (
        "input_sneak",
        "net/minecraft/util/MovementInput",
        Wanted::Field("sneak", "Z"),
    ),
    (
        "potion_get_effects",
        "net/minecraft/item/ItemPotion",
        Wanted::Overload(
            "getEffects",
            "(Lnet/minecraft/item/ItemStack;)Ljava/util/List;",
        ),
    ),
    (
        "potion_effect_id",
        "net/minecraft/potion/PotionEffect",
        Wanted::Method("getPotionID"),
    ),
    (
        "potion_effect_amplifier",
        "net/minecraft/potion/PotionEffect",
        Wanted::Method("getAmplifier"),
    ),
    (
        "display_gui_screen",
        "net/minecraft/client/Minecraft",
        Wanted::Method("displayGuiScreen"),
    ),
    (
        "new_gui_inventory",
        "net/minecraft/client/gui/inventory/GuiInventory",
        Wanted::Ctor("(Lnet/minecraft/entity/player/EntityPlayer;)V"),
    ),
    (
        "close_screen",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Method("closeScreen"),
    ),
    (
        "open_container",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Field("openContainer", "Lnet/minecraft/inventory/Container;"),
    ),
    (
        "container_window_id",
        "net/minecraft/inventory/Container",
        Wanted::Field("windowId", "I"),
    ),
    (
        "gui_hovered_slot",
        "net/minecraft/client/gui/inventory/GuiContainer",
        Wanted::Field("theSlot", "Lnet/minecraft/inventory/Slot;"),
    ),
    (
        "slot_number",
        "net/minecraft/inventory/Slot",
        Wanted::Field("slotNumber", "I"),
    ),
    (
        "window_click",
        "net/minecraft/client/multiplayer/PlayerControllerMP",
        Wanted::Method("windowClick"),
    ),
    (
        "new_client_status",
        "net/minecraft/network/play/client/C16PacketClientStatus",
        Wanted::Ctor("(Lnet/minecraft/network/play/client/C16PacketClientStatus$EnumState;)V"),
    ),
    (
        "open_inventory_status",
        "net/minecraft/network/play/client/C16PacketClientStatus$EnumState",
        Wanted::Field(
            "OPEN_INVENTORY_ACHIEVEMENT",
            "Lnet/minecraft/network/play/client/C16PacketClientStatus$EnumState;",
        ),
    ),
    (
        "get_equipment_in_slot",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("getEquipmentInSlot"),
    ),
    (
        "stack_size",
        "net/minecraft/item/ItemStack",
        Wanted::Field("stackSize", "I"),
    ),
    (
        "enchantment_tag_list",
        "net/minecraft/item/ItemStack",
        Wanted::Method("getEnchantmentTagList"),
    ),
    (
        "tag_list_count",
        "net/minecraft/nbt/NBTTagList",
        Wanted::Method("tagCount"),
    ),
    (
        "tag_list_compound_at",
        "net/minecraft/nbt/NBTTagList",
        Wanted::Method("getCompoundTagAt"),
    ),
    (
        "compound_get_short",
        "net/minecraft/nbt/NBTTagCompound",
        Wanted::Overload("getShort", "(Ljava/lang/String;)S"),
    ),
    (
        "hurt_camera_effect",
        "net/minecraft/client/renderer/EntityRenderer",
        Wanted::Method("hurtCameraEffect"),
    ),
    (
        "orient_camera",
        "net/minecraft/client/renderer/EntityRenderer",
        Wanted::Method("orientCamera"),
    ),
    (
        "client_chunk_provider",
        "net/minecraft/client/multiplayer/WorldClient",
        Wanted::Field(
            "clientChunkProvider",
            "Lnet/minecraft/client/multiplayer/ChunkProviderClient;",
        ),
    ),
    (
        "chunk_listing",
        "net/minecraft/client/multiplayer/ChunkProviderClient",
        Wanted::Field("chunkListing", "Ljava/util/List;"),
    ),
    (
        "chunk_x",
        "net/minecraft/world/chunk/Chunk",
        Wanted::Field("xPosition", "I"),
    ),
    (
        "chunk_z",
        "net/minecraft/world/chunk/Chunk",
        Wanted::Field("zPosition", "I"),
    ),
    (
        "storage_arrays",
        "net/minecraft/world/chunk/Chunk",
        Wanted::Field(
            "storageArrays",
            "[Lnet/minecraft/world/chunk/storage/ExtendedBlockStorage;",
        ),
    ),
    (
        "storage_y_base",
        "net/minecraft/world/chunk/storage/ExtendedBlockStorage",
        Wanted::Field("yBase", "I"),
    ),
    (
        "storage_metadata",
        "net/minecraft/world/chunk/storage/ExtendedBlockStorage",
        Wanted::Method("getExtBlockMetadata"),
    ),
    (
        "get_id_from_block",
        "net/minecraft/block/Block",
        Wanted::Method("getIdFromBlock"),
    ),
    (
        "get_block_by_id",
        "net/minecraft/block/Block",
        Wanted::Method("getBlockById"),
    ),
    (
        "new_block_stack",
        "net/minecraft/item/ItemStack",
        Wanted::Ctor("(Lnet/minecraft/block/Block;II)V"),
    ),
    (
        "current_screen",
        "net/minecraft/client/Minecraft",
        Wanted::Field("currentScreen", "Lnet/minecraft/client/gui/GuiScreen;"),
    ),
    (
        "timer",
        "net/minecraft/client/Minecraft",
        Wanted::Field("timer", "Lnet/minecraft/util/Timer;"),
    ),
    (
        "render_partial_ticks",
        "net/minecraft/util/Timer",
        Wanted::Field("renderPartialTicks", "F"),
    ),
    (
        "viewer_pos_x",
        "net/minecraft/client/renderer/entity/RenderManager",
        Wanted::Field("viewerPosX", "D"),
    ),
    (
        "viewer_pos_y",
        "net/minecraft/client/renderer/entity/RenderManager",
        Wanted::Field("viewerPosY", "D"),
    ),
    (
        "viewer_pos_z",
        "net/minecraft/client/renderer/entity/RenderManager",
        Wanted::Field("viewerPosZ", "D"),
    ),
    (
        "last_tick_pos_x",
        "net/minecraft/entity/Entity",
        Wanted::Field("lastTickPosX", "D"),
    ),
    (
        "last_tick_pos_y",
        "net/minecraft/entity/Entity",
        Wanted::Field("lastTickPosY", "D"),
    ),
    (
        "last_tick_pos_z",
        "net/minecraft/entity/Entity",
        Wanted::Field("lastTickPosZ", "D"),
    ),
    (
        "width",
        "net/minecraft/entity/Entity",
        Wanted::Field("width", "F"),
    ),
    (
        "height",
        "net/minecraft/entity/Entity",
        Wanted::Field("height", "F"),
    ),
    (
        "end_start_section",
        "net/minecraft/profiler/Profiler",
        Wanted::Method("endStartSection"),
    ),
    (
        "end_section",
        "net/minecraft/profiler/Profiler",
        Wanted::Method("endSection"),
    ),
    (
        "game_settings",
        "net/minecraft/client/Minecraft",
        Wanted::Field(
            "gameSettings",
            "Lnet/minecraft/client/settings/GameSettings;",
        ),
    ),
    (
        "third_person_view",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field("thirdPersonView", "I"),
    ),
    (
        "mouse_sensitivity",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field("mouseSensitivity", "F"),
    ),
    (
        "player_entities",
        "net/minecraft/world/World",
        Wanted::Field("playerEntities", "Ljava/util/List;"),
    ),
    (
        "tick",
        "net/minecraft/client/Minecraft",
        Wanted::Method("runTick"),
    ),
    (
        "in_game_has_focus",
        "net/minecraft/client/Minecraft",
        Wanted::Field("inGameHasFocus", "Z"),
    ),
    (
        "set_ingame_focus",
        "net/minecraft/client/Minecraft",
        Wanted::Method("setIngameFocus"),
    ),
    (
        "set_ingame_not_in_focus",
        "net/minecraft/client/Minecraft",
        Wanted::Method("setIngameNotInFocus"),
    ),
    (
        "get_minecraft",
        "net/minecraft/client/Minecraft",
        Wanted::Method("getMinecraft"),
    ),
    (
        "minecraft_session",
        "net/minecraft/client/Minecraft",
        Wanted::Field("session", "Lnet/minecraft/util/Session;"),
    ),
    (
        "session_ctor",
        "net/minecraft/util/Session",
        Wanted::Ctor("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"),
    ),
    (
        "the_world",
        "net/minecraft/client/Minecraft",
        Wanted::Field("theWorld", "Lnet/minecraft/client/multiplayer/WorldClient;"),
    ),
    (
        "ingame_gui",
        "net/minecraft/client/Minecraft",
        Wanted::Field("ingameGUI", "Lnet/minecraft/client/gui/GuiIngame;"),
    ),
    (
        "get_chat_gui",
        "net/minecraft/client/gui/GuiIngame",
        Wanted::Method("getChatGUI"),
    ),
    (
        "print_chat_message",
        "net/minecraft/client/gui/GuiNewChat",
        Wanted::Method("printChatMessage"),
    ),
    (
        "pos_x",
        "net/minecraft/entity/Entity",
        Wanted::Field("posX", "D"),
    ),
    (
        "pos_y",
        "net/minecraft/entity/Entity",
        Wanted::Field("posY", "D"),
    ),
    (
        "pos_z",
        "net/minecraft/entity/Entity",
        Wanted::Field("posZ", "D"),
    ),
    (
        "rotation_yaw",
        "net/minecraft/entity/Entity",
        Wanted::Field("rotationYaw", "F"),
    ),
    (
        "rotation_pitch",
        "net/minecraft/entity/Entity",
        Wanted::Field("rotationPitch", "F"),
    ),
    (
        "prev_rotation_yaw",
        "net/minecraft/entity/Entity",
        Wanted::Field("prevRotationYaw", "F"),
    ),
    (
        "prev_rotation_pitch",
        "net/minecraft/entity/Entity",
        Wanted::Field("prevRotationPitch", "F"),
    ),
    (
        "set_angles",
        "net/minecraft/entity/Entity",
        Wanted::Method("setAngles"),
    ),
    (
        "render_arm_yaw",
        "net/minecraft/client/entity/EntityPlayerSP",
        Wanted::Field("renderArmYaw", "F"),
    ),
    (
        "render_arm_pitch",
        "net/minecraft/client/entity/EntityPlayerSP",
        Wanted::Field("renderArmPitch", "F"),
    ),
    (
        "prev_render_arm_yaw",
        "net/minecraft/client/entity/EntityPlayerSP",
        Wanted::Field("prevRenderArmYaw", "F"),
    ),
    (
        "prev_render_arm_pitch",
        "net/minecraft/client/entity/EntityPlayerSP",
        Wanted::Field("prevRenderArmPitch", "F"),
    ),
    (
        "update_player_move_state",
        "net/minecraft/util/MovementInputFromOptions",
        Wanted::Method("updatePlayerMoveState"),
    ),
    (
        "do_render_entity",
        "net/minecraft/client/renderer/entity/RenderManager",
        Wanted::Method("doRenderEntity"),
    ),
    (
        "item_has_effect",
        "net/minecraft/item/ItemStack",
        Wanted::Overload("hasEffect", "()Z"),
    ),
    (
        "item_is_enchanted",
        "net/minecraft/item/ItemStack",
        Wanted::Method("isItemEnchanted"),
    ),
    (
        "set_rotation_angles",
        "net/minecraft/client/model/ModelBiped",
        Wanted::Method("setRotationAngles"),
    ),
    (
        "on_ground",
        "net/minecraft/entity/Entity",
        Wanted::Field("onGround", "Z"),
    ),
    (
        "get_formatted_text",
        "net/minecraft/util/IChatComponent",
        Wanted::Method("getFormattedText"),
    ),
    (
        "get_health",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("getHealth"),
    ),
    (
        "get_max_health",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("getMaxHealth"),
    ),
    (
        "get_total_armor_value",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("getTotalArmorValue"),
    ),
    (
        "get_location_skin",
        "net/minecraft/client/entity/AbstractClientPlayer",
        Wanted::Overload("getLocationSkin", "()Lnet/minecraft/util/ResourceLocation;"),
    ),
    (
        "bind_texture",
        "net/minecraft/client/renderer/texture/TextureManager",
        Wanted::Method("bindTexture"),
    ),
    (
        "get_texture",
        "net/minecraft/client/renderer/texture/TextureManager",
        Wanted::Method("getTexture"),
    ),
    (
        "gl_texture_id",
        "net/minecraft/client/renderer/texture/ITextureObject",
        Wanted::Method("getGlTextureId"),
    ),
    (
        "minecraft_texture_manager",
        "net/minecraft/client/Minecraft",
        Wanted::Method("getTextureManager"),
    ),
    (
        "get_entity_string",
        "net/minecraft/entity/EntityList",
        Wanted::Method("getEntityString"),
    ),
    (
        "loaded_entity_list",
        "net/minecraft/world/World",
        Wanted::Field("loadedEntityList", "Ljava/util/List;"),
    ),
    (
        "new_chat_text",
        "net/minecraft/util/ChatComponentText",
        Wanted::Ctor("(Ljava/lang/String;)V"),
    ),
    (
        "left_click_counter",
        "net/minecraft/client/Minecraft",
        Wanted::Field("leftClickCounter", "I"),
    ),
    (
        "click_mouse",
        "net/minecraft/client/Minecraft",
        Wanted::Method("clickMouse"),
    ),
    (
        "right_click_mouse",
        "net/minecraft/client/Minecraft",
        Wanted::Method("rightClickMouse"),
    ),
    (
        "object_mouse_over",
        "net/minecraft/client/Minecraft",
        Wanted::Field(
            "objectMouseOver",
            "Lnet/minecraft/util/MovingObjectPosition;",
        ),
    ),
    (
        "pointed_entity",
        "net/minecraft/client/Minecraft",
        Wanted::Field("pointedEntity", "Lnet/minecraft/entity/Entity;"),
    ),
    (
        "renderer_pointed_entity",
        "net/minecraft/client/renderer/EntityRenderer",
        Wanted::Field("pointedEntity", "Lnet/minecraft/entity/Entity;"),
    ),
    (
        "player_controller",
        "net/minecraft/client/Minecraft",
        Wanted::Field(
            "playerController",
            "Lnet/minecraft/client/multiplayer/PlayerControllerMP;",
        ),
    ),
    (
        "block_hit_delay",
        "net/minecraft/client/multiplayer/PlayerControllerMP",
        Wanted::Field("blockHitDelay", "I"),
    ),
    (
        "block_reach_distance",
        "net/minecraft/client/multiplayer/PlayerControllerMP",
        Wanted::Method("getBlockReachDistance"),
    ),
    (
        "extended_reach",
        "net/minecraft/client/multiplayer/PlayerControllerMP",
        Wanted::Method("extendedReach"),
    ),
    (
        "get_mouse_over",
        "net/minecraft/client/renderer/EntityRenderer",
        Wanted::Method("getMouseOver"),
    ),
    (
        "riding_entity",
        "net/minecraft/entity/Entity",
        Wanted::Field("ridingEntity", "Lnet/minecraft/entity/Entity;"),
    ),
    (
        "can_be_collided_with",
        "net/minecraft/entity/Entity",
        Wanted::Method("canBeCollidedWith"),
    ),
    (
        "collision_border_size",
        "net/minecraft/entity/Entity",
        Wanted::Method("getCollisionBorderSize"),
    ),
    (
        "vec_x",
        "net/minecraft/util/Vec3",
        Wanted::Field("xCoord", "D"),
    ),
    (
        "vec_y",
        "net/minecraft/util/Vec3",
        Wanted::Field("yCoord", "D"),
    ),
    (
        "vec_z",
        "net/minecraft/util/Vec3",
        Wanted::Field("zCoord", "D"),
    ),
    (
        "type_of_hit",
        "net/minecraft/util/MovingObjectPosition",
        Wanted::Field(
            "typeOfHit",
            "Lnet/minecraft/util/MovingObjectPosition$MovingObjectType;",
        ),
    ),
    (
        "hit_vec",
        "net/minecraft/util/MovingObjectPosition",
        Wanted::Field("hitVec", "Lnet/minecraft/util/Vec3;"),
    ),
    (
        "new_entity_hit",
        "net/minecraft/util/MovingObjectPosition",
        Wanted::Ctor("(Lnet/minecraft/entity/Entity;Lnet/minecraft/util/Vec3;)V"),
    ),
    (
        "min_x",
        "net/minecraft/util/AxisAlignedBB",
        Wanted::Field("minX", "D"),
    ),
    (
        "min_y",
        "net/minecraft/util/AxisAlignedBB",
        Wanted::Field("minY", "D"),
    ),
    (
        "min_z",
        "net/minecraft/util/AxisAlignedBB",
        Wanted::Field("minZ", "D"),
    ),
    (
        "max_x",
        "net/minecraft/util/AxisAlignedBB",
        Wanted::Field("maxX", "D"),
    ),
    (
        "max_y",
        "net/minecraft/util/AxisAlignedBB",
        Wanted::Field("maxY", "D"),
    ),
    (
        "max_z",
        "net/minecraft/util/AxisAlignedBB",
        Wanted::Field("maxZ", "D"),
    ),
    (
        "receive_packet",
        "net/minecraft/network/NetworkManager",
        Wanted::Overload(
            "channelRead0",
            "(Lio/netty/channel/ChannelHandlerContext;Lnet/minecraft/network/Packet;)V",
        ),
    ),
    (
        "is_channel_open",
        "net/minecraft/network/NetworkManager",
        Wanted::Method("isChannelOpen"),
    ),
    (
        "connection_handler",
        "net/minecraft/network/NetworkManager",
        Wanted::Method("getNetHandler"),
    ),
    (
        "process_packet",
        "net/minecraft/network/Packet",
        Wanted::Method("processPacket"),
    ),
    (
        "get_entity_id",
        "net/minecraft/entity/Entity",
        Wanted::Method("getEntityId"),
    ),
    (
        "server_pos_x",
        "net/minecraft/entity/Entity",
        Wanted::Field("serverPosX", "I"),
    ),
    (
        "server_pos_y",
        "net/minecraft/entity/Entity",
        Wanted::Field("serverPosY", "I"),
    ),
    (
        "server_pos_z",
        "net/minecraft/entity/Entity",
        Wanted::Field("serverPosZ", "I"),
    ),
    (
        "is_entity_alive",
        "net/minecraft/entity/Entity",
        Wanted::Method("isEntityAlive"),
    ),
    (
        "is_invisible",
        "net/minecraft/entity/Entity",
        Wanted::Method("isInvisible"),
    ),
    (
        "is_on_same_team",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("isOnSameTeam"),
    ),
    (
        "is_using_item",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Method("isUsingItem"),
    ),
    (
        "hurt_time",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("hurtTime", "I"),
    ),
    (
        "max_hurt_time",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("maxHurtTime", "I"),
    ),
    (
        "entity_hit",
        "net/minecraft/util/MovingObjectPosition",
        Wanted::Field("entityHit", "Lnet/minecraft/entity/Entity;"),
    ),
    (
        "get_entity_by_id",
        "net/minecraft/world/World",
        Wanted::Method("getEntityByID"),
    ),
    (
        "is_singleplayer",
        "net/minecraft/client/Minecraft",
        Wanted::Method("isSingleplayer"),
    ),
    (
        "movement_input",
        "net/minecraft/client/entity/EntityPlayerSP",
        Wanted::Field("movementInput", "Lnet/minecraft/util/MovementInput;"),
    ),
    (
        "move_forward",
        "net/minecraft/util/MovementInput",
        Wanted::Field("moveForward", "F"),
    ),
    (
        "move_strafe",
        "net/minecraft/util/MovementInput",
        Wanted::Field("moveStrafe", "F"),
    ),
    (
        "living_strafing",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("moveStrafing", "F"),
    ),
    (
        "living_forward",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("moveForward", "F"),
    ),
    (
        "is_jumping",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("isJumping", "Z"),
    ),
    (
        "jump_ticks",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("jumpTicks", "I"),
    ),
    (
        "motion_x",
        "net/minecraft/entity/Entity",
        Wanted::Field("motionX", "D"),
    ),
    (
        "motion_y",
        "net/minecraft/entity/Entity",
        Wanted::Field("motionY", "D"),
    ),
    (
        "motion_z",
        "net/minecraft/entity/Entity",
        Wanted::Field("motionZ", "D"),
    ),
    (
        "step_height",
        "net/minecraft/entity/Entity",
        Wanted::Field("stepHeight", "F"),
    ),
    (
        "other_player_increments",
        "net/minecraft/client/entity/EntityOtherPlayerMP",
        Wanted::Field("otherPlayerMPPosRotationIncrements", "I"),
    ),
    (
        "other_player_x",
        "net/minecraft/client/entity/EntityOtherPlayerMP",
        Wanted::Field("otherPlayerMPX", "D"),
    ),
    (
        "other_player_y",
        "net/minecraft/client/entity/EntityOtherPlayerMP",
        Wanted::Field("otherPlayerMPY", "D"),
    ),
    (
        "other_player_z",
        "net/minecraft/client/entity/EntityOtherPlayerMP",
        Wanted::Field("otherPlayerMPZ", "D"),
    ),
    (
        "new_pos_increments",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("newPosRotationIncrements", "I"),
    ),
    (
        "new_pos_x",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("newPosX", "D"),
    ),
    (
        "new_pos_y",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("newPosY", "D"),
    ),
    (
        "new_pos_z",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("newPosZ", "D"),
    ),
    (
        "capabilities",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Field(
            "capabilities",
            "Lnet/minecraft/entity/player/PlayerCapabilities;",
        ),
    ),
    (
        "is_flying",
        "net/minecraft/entity/player/PlayerCapabilities",
        Wanted::Field("isFlying", "Z"),
    ),
    (
        "slipperiness",
        "net/minecraft/block/Block",
        Wanted::Field("slipperiness", "F"),
    ),
    (
        "jump_potion",
        "net/minecraft/potion/Potion",
        Wanted::Field("jump", "Lnet/minecraft/potion/Potion;"),
    ),
    (
        "ai_move_speed",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("getAIMoveSpeed"),
    ),
    (
        "is_on_ladder",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("isOnLadder"),
    ),
    (
        "active_potion_effect",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("getActivePotionEffect"),
    ),
    (
        "amplifier",
        "net/minecraft/potion/PotionEffect",
        Wanted::Method("getAmplifier"),
    ),
    (
        "is_sprinting",
        "net/minecraft/entity/Entity",
        Wanted::Method("isSprinting"),
    ),
    (
        "is_sneaking",
        "net/minecraft/entity/Entity",
        Wanted::Method("isSneaking"),
    ),
    (
        "is_in_water",
        "net/minecraft/entity/Entity",
        Wanted::Method("isInWater"),
    ),
    (
        "get_eye_height",
        "net/minecraft/entity/Entity",
        Wanted::Method("getEyeHeight"),
    ),
    (
        "colliding_boxes",
        "net/minecraft/world/World",
        Wanted::Method("getCollidingBoundingBoxes"),
    ),
    (
        "update_timer",
        "net/minecraft/util/Timer",
        Wanted::Method("updateTimer"),
    ),
    (
        "elapsed_ticks",
        "net/minecraft/util/Timer",
        Wanted::Field("elapsedTicks", "I"),
    ),
    (
        "elapsed_partial_ticks",
        "net/minecraft/util/Timer",
        Wanted::Field("elapsedPartialTicks", "F"),
    ),
    (
        "attack_entity",
        "net/minecraft/client/multiplayer/PlayerControllerMP",
        Wanted::Method("attackEntity"),
    ),
    (
        "attack_target_entity",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Method("attackTargetEntityWithCurrentItem"),
    ),
    (
        "local_set_sprinting",
        "net/minecraft/client/entity/EntityPlayerSP",
        Wanted::Method("setSprinting"),
    ),
    (
        "player_packet_x",
        "net/minecraft/network/play/client/C03PacketPlayer",
        Wanted::Field("x", "D"),
    ),
    (
        "player_packet_y",
        "net/minecraft/network/play/client/C03PacketPlayer",
        Wanted::Field("y", "D"),
    ),
    (
        "player_packet_z",
        "net/minecraft/network/play/client/C03PacketPlayer",
        Wanted::Field("z", "D"),
    ),
    (
        "key_bind_sprint",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field(
            "keyBindSprint",
            "Lnet/minecraft/client/settings/KeyBinding;",
        ),
    ),
    (
        "key_bind_forward",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field(
            "keyBindForward",
            "Lnet/minecraft/client/settings/KeyBinding;",
        ),
    ),
    (
        "key_bind_back",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field("keyBindBack", "Lnet/minecraft/client/settings/KeyBinding;"),
    ),
    (
        "key_bind_left",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field("keyBindLeft", "Lnet/minecraft/client/settings/KeyBinding;"),
    ),
    (
        "key_bind_right",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field("keyBindRight", "Lnet/minecraft/client/settings/KeyBinding;"),
    ),
    (
        "key_bind_jump",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field("keyBindJump", "Lnet/minecraft/client/settings/KeyBinding;"),
    ),
    (
        "key_bind_sneak",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field("keyBindSneak", "Lnet/minecraft/client/settings/KeyBinding;"),
    ),
    (
        "key_pressed",
        "net/minecraft/client/settings/KeyBinding",
        Wanted::Field("pressed", "Z"),
    ),
    (
        "key_code",
        "net/minecraft/client/settings/KeyBinding",
        Wanted::Field("keyCode", "I"),
    ),
    (
        "explosion_x",
        "net/minecraft/network/play/server/S27PacketExplosion",
        Wanted::Field("field_149152_f", "F"),
    ),
    (
        "explosion_y",
        "net/minecraft/network/play/server/S27PacketExplosion",
        Wanted::Field("field_149153_g", "F"),
    ),
    (
        "explosion_z",
        "net/minecraft/network/play/server/S27PacketExplosion",
        Wanted::Field("field_149159_h", "F"),
    ),
    (
        "ticks_existed",
        "net/minecraft/entity/Entity",
        Wanted::Field("ticksExisted", "I"),
    ),
    (
        "is_burning",
        "net/minecraft/entity/Entity",
        Wanted::Method("isBurning"),
    ),
    (
        "set_sprinting",
        "net/minecraft/entity/Entity",
        Wanted::Method("setSprinting"),
    ),
    (
        "set_velocity",
        "net/minecraft/entity/Entity",
        Wanted::Method("setVelocity"),
    ),
    (
        "add_to_send_queue",
        "net/minecraft/client/network/NetHandlerPlayClient",
        Wanted::Method("addToSendQueue"),
    ),
    (
        "new_use_entity",
        "net/minecraft/network/play/client/C02PacketUseEntity",
        Wanted::Ctor(
            "(Lnet/minecraft/entity/Entity;Lnet/minecraft/network/play/client/C02PacketUseEntity$Action;)V",
        ),
    ),
    (
        "use_entity_attack",
        "net/minecraft/network/play/client/C02PacketUseEntity$Action",
        Wanted::Field(
            "ATTACK",
            "Lnet/minecraft/network/play/client/C02PacketUseEntity$Action;",
        ),
    ),
    (
        "input_jump",
        "net/minecraft/util/MovementInput",
        Wanted::Field("jump", "Z"),
    ),
    (
        "knockback_modifier",
        "net/minecraft/enchantment/EnchantmentHelper",
        Wanted::Method("getKnockbackModifier"),
    ),
    (
        "get_held_item",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Method("getHeldItem"),
    ),
    (
        "get_stack_item",
        "net/minecraft/item/ItemStack",
        Wanted::Method("getItem"),
    ),
    (
        "max_item_use_duration",
        "net/minecraft/item/Item",
        Wanted::Method("getMaxItemUseDuration"),
    ),
    (
        "ray_trace_blocks",
        "net/minecraft/world/World",
        Wanted::Overload(
            "rayTraceBlocks",
            "(Lnet/minecraft/util/Vec3;Lnet/minecraft/util/Vec3;ZZZ)Lnet/minecraft/util/MovingObjectPosition;",
        ),
    ),
    (
        "block_material",
        "net/minecraft/block/Block",
        Wanted::Method("getMaterial"),
    ),
    (
        "material_is_liquid",
        "net/minecraft/block/material/Material",
        Wanted::Method("isLiquid"),
    ),
    (
        "item_in_use_count",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Method("getItemInUseCount"),
    ),
    (
        "stack_metadata",
        "net/minecraft/item/ItemStack",
        Wanted::Method("getMetadata"),
    ),
    (
        "stack_is_damageable",
        "net/minecraft/item/ItemStack",
        Wanted::Method("isItemStackDamageable"),
    ),
    (
        "is_splash_potion",
        "net/minecraft/item/ItemPotion",
        Wanted::Method("isSplash"),
    ),
    (
        "arrow_in_ground",
        "net/minecraft/entity/projectile/EntityArrow",
        Wanted::Field("inGround", "Z"),
    ),
    (
        "arrow_shooting_entity",
        "net/minecraft/entity/projectile/EntityArrow",
        Wanted::Field("shootingEntity", "Lnet/minecraft/entity/Entity;"),
    ),
    (
        "throwable_in_ground",
        "net/minecraft/entity/projectile/EntityThrowable",
        Wanted::Field("inGround", "Z"),
    ),
    (
        "throwable_get_thrower",
        "net/minecraft/entity/projectile/EntityThrowable",
        Wanted::Method("getThrower"),
    ),
    (
        "view_bobbing",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field("viewBobbing", "Z"),
    ),
    (
        "distance_walked_modified",
        "net/minecraft/entity/Entity",
        Wanted::Field("distanceWalkedModified", "F"),
    ),
    (
        "prev_distance_walked_modified",
        "net/minecraft/entity/Entity",
        Wanted::Field("prevDistanceWalkedModified", "F"),
    ),
    (
        "camera_yaw",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Field("cameraYaw", "F"),
    ),
    (
        "prev_camera_yaw",
        "net/minecraft/entity/player/EntityPlayer",
        Wanted::Field("prevCameraYaw", "F"),
    ),
    (
        "camera_pitch",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("cameraPitch", "F"),
    ),
    (
        "prev_camera_pitch",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Field("prevCameraPitch", "F"),
    ),
    (
        "entity_renderer",
        "net/minecraft/client/Minecraft",
        Wanted::Field(
            "entityRenderer",
            "Lnet/minecraft/client/renderer/EntityRenderer;",
        ),
    ),
    (
        "setup_overlay_rendering",
        "net/minecraft/client/renderer/EntityRenderer",
        Wanted::Method("setupOverlayRendering"),
    ),
    (
        "enable_gui_item_lighting",
        "net/minecraft/client/renderer/RenderHelper",
        Wanted::Method("enableGUIStandardItemLighting"),
    ),
    (
        "disable_item_lighting",
        "net/minecraft/client/renderer/RenderHelper",
        Wanted::Method("disableStandardItemLighting"),
    ),
    (
        "get_scaled_width",
        "net/minecraft/client/gui/ScaledResolution",
        Wanted::Method("getScaledWidth"),
    ),
    (
        "get_scaled_height",
        "net/minecraft/client/gui/ScaledResolution",
        Wanted::Method("getScaledHeight"),
    ),
    (
        "new_item_stack",
        "net/minecraft/item/ItemStack",
        Wanted::Ctor("(Lnet/minecraft/item/Item;)V"),
    ),
    (
        "item_arrow",
        "net/minecraft/init/Items",
        Wanted::Field("arrow", "Lnet/minecraft/item/Item;"),
    ),
    (
        "item_ender_pearl",
        "net/minecraft/init/Items",
        Wanted::Field("ender_pearl", "Lnet/minecraft/item/Item;"),
    ),
    (
        "item_experience_bottle",
        "net/minecraft/init/Items",
        Wanted::Field("experience_bottle", "Lnet/minecraft/item/Item;"),
    ),
    (
        "item_snowball",
        "net/minecraft/init/Items",
        Wanted::Field("snowball", "Lnet/minecraft/item/Item;"),
    ),
    (
        "item_egg",
        "net/minecraft/init/Items",
        Wanted::Field("egg", "Lnet/minecraft/item/Item;"),
    ),
    (
        "potion_damage",
        "net/minecraft/entity/projectile/EntityPotion",
        Wanted::Field("potionDamage", "Lnet/minecraft/item/ItemStack;"),
    ),
    (
        "item_registry",
        "net/minecraft/item/Item",
        Wanted::Field("itemRegistry", "Lnet/minecraft/util/RegistryNamespaced;"),
    ),
    (
        "registry_name",
        "net/minecraft/util/RegistryNamespaced",
        Wanted::Method("getNameForObject"),
    ),
    (
        "block_from_item",
        "net/minecraft/block/Block",
        Wanted::Method("getBlockFromItem"),
    ),
    (
        "stack_display_name",
        "net/minecraft/item/ItemStack",
        Wanted::Method("getDisplayName"),
    ),
    (
        "ambient_occlusion",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field("ambientOcclusion", "I"),
    ),
    (
        "gamma_setting",
        "net/minecraft/client/settings/GameSettings",
        Wanted::Field("gammaSetting", "F"),
    ),
    (
        "render_global",
        "net/minecraft/client/Minecraft",
        Wanted::Field(
            "renderGlobal",
            "Lnet/minecraft/client/renderer/RenderGlobal;",
        ),
    ),
    (
        "load_renderers",
        "net/minecraft/client/renderer/RenderGlobal",
        Wanted::Method("loadRenderers"),
    ),
    (
        "update_lightmap",
        "net/minecraft/client/renderer/EntityRenderer",
        Wanted::Method("updateLightmap"),
    ),
    (
        "should_side_be_rendered",
        "net/minecraft/block/Block",
        Wanted::Method("shouldSideBeRendered"),
    ),
    (
        "new_framebuffer",
        "net/minecraft/client/shader/Framebuffer",
        Wanted::Ctor("(IIZ)V"),
    ),
    (
        "framebuffer_bind",
        "net/minecraft/client/shader/Framebuffer",
        Wanted::Method("bindFramebuffer"),
    ),
    (
        "framebuffer_color",
        "net/minecraft/client/shader/Framebuffer",
        Wanted::Method("setFramebufferColor"),
    ),
    (
        "framebuffer_render",
        "net/minecraft/client/shader/Framebuffer",
        Wanted::Method("framebufferRender"),
    ),
    (
        "get_framebuffer",
        "net/minecraft/client/Minecraft",
        Wanted::Method("getFramebuffer"),
    ),
    (
        "framebuffer_object",
        "net/minecraft/client/shader/Framebuffer",
        Wanted::Field("framebufferObject", "I"),
    ),
    (
        "framebuffer_clear",
        "net/minecraft/client/shader/Framebuffer",
        Wanted::Method("framebufferClear"),
    ),
    (
        "framebuffer_delete",
        "net/minecraft/client/shader/Framebuffer",
        Wanted::Method("deleteFramebuffer"),
    ),
    (
        "framebuffer_enabled",
        "net/minecraft/client/renderer/OpenGlHelper",
        Wanted::Method("isFramebufferEnabled"),
    ),
];

const MEMBERS_1_8_9: &[(&str, &str, Wanted)] = &[
    (
        "stack_max_damage",
        "net/minecraft/item/ItemStack",
        Wanted::Method("getMaxDamage"),
    ),
    (
        "view_entity_field",
        "net/minecraft/client/Minecraft",
        Wanted::Field("renderViewEntity", "Lnet/minecraft/entity/Entity;"),
    ),
    (
        "render_manager",
        "net/minecraft/client/Minecraft",
        Wanted::Method("getRenderManager"),
    ),
    (
        "model_view",
        "net/minecraft/client/renderer/ActiveRenderInfo",
        Wanted::Field("MODELVIEW", "Ljava/nio/FloatBuffer;"),
    ),
    (
        "projection",
        "net/minecraft/client/renderer/ActiveRenderInfo",
        Wanted::Field("PROJECTION", "Ljava/nio/FloatBuffer;"),
    ),
    (
        "frame",
        "net/minecraft/client/Minecraft",
        Wanted::Method("updateDisplay"),
    ),
    (
        "the_player",
        "net/minecraft/client/Minecraft",
        Wanted::Field("thePlayer", "Lnet/minecraft/client/entity/EntityPlayerSP;"),
    ),
    (
        "player_on_update",
        "net/minecraft/client/entity/EntityPlayerSP",
        Wanted::Method("onUpdate"),
    ),
    (
        "get_name",
        "net/minecraft/entity/Entity",
        Wanted::Method("getName"),
    ),
    (
        "get_display_name",
        "net/minecraft/entity/Entity",
        Wanted::Method("getDisplayName"),
    ),
    (
        "render_living_label",
        "net/minecraft/client/renderer/entity/RendererLivingEntity",
        Wanted::Overload(
            "renderName",
            "(Lnet/minecraft/entity/EntityLivingBase;DDD)V",
        ),
    ),
    (
        "send_chat_message",
        "net/minecraft/client/entity/EntityPlayerSP",
        Wanted::Method("sendChatMessage"),
    ),
    (
        "render_view_entity",
        "net/minecraft/client/Minecraft",
        Wanted::Method("getRenderViewEntity"),
    ),
    (
        "ray_trace",
        "net/minecraft/entity/Entity",
        Wanted::Method("rayTrace"),
    ),
    (
        "get_position_eyes",
        "net/minecraft/entity/Entity",
        Wanted::Method("getPositionEyes"),
    ),
    (
        "get_look",
        "net/minecraft/entity/Entity",
        Wanted::Method("getLook"),
    ),
    (
        "entity_bounding_box",
        "net/minecraft/entity/Entity",
        Wanted::Method("getEntityBoundingBox"),
    ),
    (
        "entities_excluding",
        "net/minecraft/world/World",
        Wanted::Method("getEntitiesWithinAABBExcludingEntity"),
    ),
    (
        "create_vec",
        "net/minecraft/util/Vec3",
        Wanted::Ctor("(DDD)V"),
    ),
    (
        "create_bounding_box",
        "net/minecraft/util/AxisAlignedBB",
        Wanted::Ctor("(DDDDDD)V"),
    ),
    (
        "move_entity",
        "net/minecraft/network/play/server/S14PacketEntity",
        Wanted::Field("entityId", "I"),
    ),
    (
        "move_x",
        "net/minecraft/network/play/server/S14PacketEntity",
        Wanted::Field("posX", "B"),
    ),
    (
        "move_y",
        "net/minecraft/network/play/server/S14PacketEntity",
        Wanted::Field("posY", "B"),
    ),
    (
        "move_z",
        "net/minecraft/network/play/server/S14PacketEntity",
        Wanted::Field("posZ", "B"),
    ),
    (
        "teleport_entity",
        "net/minecraft/network/play/server/S18PacketEntityTeleport",
        Wanted::Field("entityId", "I"),
    ),
    (
        "teleport_x",
        "net/minecraft/network/play/server/S18PacketEntityTeleport",
        Wanted::Field("posX", "I"),
    ),
    (
        "teleport_y",
        "net/minecraft/network/play/server/S18PacketEntityTeleport",
        Wanted::Field("posY", "I"),
    ),
    (
        "teleport_z",
        "net/minecraft/network/play/server/S18PacketEntityTeleport",
        Wanted::Field("posZ", "I"),
    ),
    (
        "destroyed_entities",
        "net/minecraft/network/play/server/S13PacketDestroyEntities",
        Wanted::Field("entityIDs", "[I"),
    ),
    (
        "velocity_entity",
        "net/minecraft/network/play/server/S12PacketEntityVelocity",
        Wanted::Field("entityID", "I"),
    ),
    (
        "is_in_lava",
        "net/minecraft/entity/Entity",
        Wanted::Method("isInLava"),
    ),
    (
        "get_block",
        "net/minecraft/block/state/IBlockState",
        Wanted::Method("getBlock"),
    ),
    (
        "send_packet",
        "net/minecraft/network/NetworkManager",
        Wanted::Overload("sendPacket", "(Lnet/minecraft/network/Packet;)V"),
    ),
    (
        "player_packet_moving",
        "net/minecraft/network/play/client/C03PacketPlayer",
        Wanted::Field("moving", "Z"),
    ),
    (
        "velocity_x",
        "net/minecraft/network/play/server/S12PacketEntityVelocity",
        Wanted::Field("motionX", "I"),
    ),
    (
        "velocity_y",
        "net/minecraft/network/play/server/S12PacketEntityVelocity",
        Wanted::Field("motionY", "I"),
    ),
    (
        "velocity_z",
        "net/minecraft/network/play/server/S12PacketEntityVelocity",
        Wanted::Field("motionZ", "I"),
    ),
    (
        "server_sprint_state",
        "net/minecraft/client/entity/EntityPlayerSP",
        Wanted::Field("serverSprintState", "Z"),
    ),
    (
        "send_queue",
        "net/minecraft/client/entity/EntityPlayerSP",
        Wanted::Field(
            "sendQueue",
            "Lnet/minecraft/client/network/NetHandlerPlayClient;",
        ),
    ),
    (
        "new_animation",
        "net/minecraft/network/play/client/C0APacketAnimation",
        Wanted::Ctor("()V"),
    ),
    (
        "render_item_into_gui",
        "net/minecraft/client/renderer/entity/RenderItem",
        Wanted::Method("renderItemAndEffectIntoGUI"),
    ),
    (
        "new_scaled_resolution",
        "net/minecraft/client/gui/ScaledResolution",
        Wanted::Ctor("(Lnet/minecraft/client/Minecraft;)V"),
    ),
    (
        "block_render",
        "net/minecraft/client/renderer/BlockRendererDispatcher",
        Wanted::Method("renderBlock"),
    ),
];

const MEMBERS_1_7_10: &[(&str, &str, Wanted)] = &[
    (
        "stack_max_damage",
        "net/minecraft/item/ItemStack",
        Wanted::Method("getMaxDurability"),
    ),
    (
        "view_entity_field",
        "net/minecraft/client/Minecraft",
        Wanted::Field(
            "renderViewEntity",
            "Lnet/minecraft/entity/EntityLivingBase;",
        ),
    ),
    (
        "render_manager",
        "net/minecraft/client/renderer/entity/RenderManager",
        Wanted::Field(
            "instance",
            "Lnet/minecraft/client/renderer/entity/RenderManager;",
        ),
    ),
    (
        "model_view",
        "net/minecraft/client/renderer/ActiveRenderInfo",
        Wanted::Field("modelview", "Ljava/nio/FloatBuffer;"),
    ),
    (
        "projection",
        "net/minecraft/client/renderer/ActiveRenderInfo",
        Wanted::Field("projection", "Ljava/nio/FloatBuffer;"),
    ),
    (
        "frame",
        "net/minecraft/client/Minecraft",
        Wanted::Method("resetSize"),
    ),
    (
        "the_player",
        "net/minecraft/client/Minecraft",
        Wanted::Field(
            "thePlayer",
            "Lnet/minecraft/client/entity/EntityClientPlayerMP;",
        ),
    ),
    (
        "player_on_update",
        "net/minecraft/client/entity/EntityClientPlayerMP",
        Wanted::Method("onUpdate"),
    ),
    (
        "get_name",
        "net/minecraft/entity/Entity",
        Wanted::Method("getCommandSenderName"),
    ),
    (
        "get_display_name",
        "net/minecraft/entity/Entity",
        Wanted::Method("getFormattedCommandSenderName"),
    ),
    (
        "render_living_label",
        "net/minecraft/client/renderer/entity/RendererLivingEntity",
        Wanted::Method("passSpecialRender"),
    ),
    (
        "send_chat_message",
        "net/minecraft/client/entity/EntityClientPlayerMP",
        Wanted::Method("sendChatMessage"),
    ),
    (
        "render_view_entity",
        "net/minecraft/client/Minecraft",
        Wanted::Field(
            "renderViewEntity",
            "Lnet/minecraft/entity/EntityLivingBase;",
        ),
    ),
    (
        "ray_trace",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("rayTrace"),
    ),
    (
        "get_position_eyes",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("getPosition"),
    ),
    (
        "get_look",
        "net/minecraft/entity/EntityLivingBase",
        Wanted::Method("getLook"),
    ),
    (
        "entity_bounding_box",
        "net/minecraft/entity/Entity",
        Wanted::Field("boundingBox", "Lnet/minecraft/util/AxisAlignedBB;"),
    ),
    (
        "entities_excluding",
        "net/minecraft/world/World",
        Wanted::Overload(
            "getEntitiesWithinAABBExcludingEntity",
            "(Lnet/minecraft/entity/Entity;Lnet/minecraft/util/AxisAlignedBB;)Ljava/util/List;",
        ),
    ),
    (
        "create_vec",
        "net/minecraft/util/Vec3",
        Wanted::Method("createVectorHelper"),
    ),
    (
        "create_bounding_box",
        "net/minecraft/util/AxisAlignedBB",
        Wanted::Method("getBoundingBox"),
    ),
    (
        "move_entity",
        "net/minecraft/network/play/server/S14PacketEntity",
        Wanted::Field("field_149074_a", "I"),
    ),
    (
        "move_x",
        "net/minecraft/network/play/server/S14PacketEntity",
        Wanted::Field("field_149072_b", "B"),
    ),
    (
        "move_y",
        "net/minecraft/network/play/server/S14PacketEntity",
        Wanted::Field("field_149073_c", "B"),
    ),
    (
        "move_z",
        "net/minecraft/network/play/server/S14PacketEntity",
        Wanted::Field("field_149070_d", "B"),
    ),
    (
        "teleport_entity",
        "net/minecraft/network/play/server/S18PacketEntityTeleport",
        Wanted::Field("field_149458_a", "I"),
    ),
    (
        "teleport_x",
        "net/minecraft/network/play/server/S18PacketEntityTeleport",
        Wanted::Field("field_149456_b", "I"),
    ),
    (
        "teleport_y",
        "net/minecraft/network/play/server/S18PacketEntityTeleport",
        Wanted::Field("field_149457_c", "I"),
    ),
    (
        "teleport_z",
        "net/minecraft/network/play/server/S18PacketEntityTeleport",
        Wanted::Field("field_149454_d", "I"),
    ),
    (
        "destroyed_entities",
        "net/minecraft/network/play/server/S13PacketDestroyEntities",
        Wanted::Field("field_149100_a", "[I"),
    ),
    (
        "velocity_entity",
        "net/minecraft/network/play/server/S12PacketEntityVelocity",
        Wanted::Field("field_149417_a", "I"),
    ),
    (
        "is_in_lava",
        "net/minecraft/entity/Entity",
        Wanted::Method("handleLavaMovement"),
    ),
    (
        "get_block",
        "net/minecraft/world/World",
        Wanted::Method("getBlock"),
    ),
    (
        "send_packet",
        "net/minecraft/network/NetworkManager",
        Wanted::Method("scheduleOutboundPacket"),
    ),
    (
        "player_packet_moving",
        "net/minecraft/network/play/client/C03PacketPlayer",
        Wanted::Field("field_149480_h", "Z"),
    ),
    (
        "velocity_x",
        "net/minecraft/network/play/server/S12PacketEntityVelocity",
        Wanted::Field("field_149415_b", "I"),
    ),
    (
        "velocity_y",
        "net/minecraft/network/play/server/S12PacketEntityVelocity",
        Wanted::Field("field_149416_c", "I"),
    ),
    (
        "velocity_z",
        "net/minecraft/network/play/server/S12PacketEntityVelocity",
        Wanted::Field("field_149414_d", "I"),
    ),
    (
        "server_sprint_state",
        "net/minecraft/client/entity/EntityClientPlayerMP",
        Wanted::Field("wasSprinting", "Z"),
    ),
    (
        "send_queue",
        "net/minecraft/client/entity/EntityClientPlayerMP",
        Wanted::Field(
            "sendQueue",
            "Lnet/minecraft/client/network/NetHandlerPlayClient;",
        ),
    ),
    (
        "new_animation",
        "net/minecraft/network/play/client/C0APacketAnimation",
        Wanted::Ctor("(Lnet/minecraft/entity/Entity;I)V"),
    ),
    (
        "render_item_into_gui",
        "net/minecraft/client/renderer/entity/RenderItem",
        Wanted::Method("renderItemAndEffectIntoGUI"),
    ),
    (
        "new_scaled_resolution",
        "net/minecraft/client/gui/ScaledResolution",
        Wanted::Ctor("(Lnet/minecraft/client/Minecraft;II)V"),
    ),
    (
        "block_render",
        "net/minecraft/client/renderer/RenderBlocks",
        Wanted::Method("renderBlockByRenderType"),
    ),
];

const OPTIONAL_1_8_9: &[(&str, Option<(&str, Wanted)>)] = &[
    (
        "is_current_view_entity",
        Some((
            "net/minecraft/client/entity/EntityPlayerSP",
            Wanted::Method("isCurrentViewEntity"),
        )),
    ),
    ("update_fov_modifier", None),
    (
        "get_player_info_map",
        Some((
            "net/minecraft/client/network/NetHandlerPlayClient",
            Wanted::Method("getPlayerInfoMap"),
        )),
    ),
    (
        "get_game_profile",
        Some((
            "net/minecraft/client/network/NetworkPlayerInfo",
            Wanted::Method("getGameProfile"),
        )),
    ),
    ("player_info_names", None),
    (
        "hit_block_pos",
        Some((
            "net/minecraft/util/MovingObjectPosition",
            Wanted::Method("getBlockPos"),
        )),
    ),
    (
        "block_pos_x",
        Some(("net/minecraft/util/Vec3i", Wanted::Method("getX"))),
    ),
    (
        "block_pos_y",
        Some(("net/minecraft/util/Vec3i", Wanted::Method("getY"))),
    ),
    (
        "block_pos_z",
        Some(("net/minecraft/util/Vec3i", Wanted::Method("getZ"))),
    ),
    ("hit_block_x", None),
    ("hit_block_y", None),
    ("hit_block_z", None),
    (
        "storage_data",
        Some((
            "net/minecraft/world/chunk/storage/ExtendedBlockStorage",
            Wanted::Field("data", "[C"),
        )),
    ),
    ("storage_block_lsb", None),
    (
        "get_state_id",
        Some(("net/minecraft/block/Block", Wanted::Method("getStateId"))),
    ),
    ("get_block_metadata", None),
    ("y_offset", None),
    (
        "is_spectator",
        Some((
            "net/minecraft/entity/player/EntityPlayer",
            Wanted::Method("isSpectator"),
        )),
    ),
    (
        "scheduled_tasks",
        Some((
            "net/minecraft/client/Minecraft",
            Wanted::Field("scheduledTasks", "Ljava/util/Queue;"),
        )),
    ),
    (
        "jump_upwards_motion",
        Some((
            "net/minecraft/entity/EntityLivingBase",
            Wanted::Method("getJumpUpwardsMotion"),
        )),
    ),
    (
        "get_block_state",
        Some(("net/minecraft/world/World", Wanted::Method("getBlockState"))),
    ),
    (
        "new_block_pos",
        Some(("net/minecraft/util/BlockPos", Wanted::Ctor("(DDD)V"))),
    ),
    (
        "gl_clear_color",
        Some((
            "net/minecraft/client/renderer/GlStateManager",
            Wanted::Method("clearColor"),
        )),
    ),
    (
        "get_render_item",
        Some((
            "net/minecraft/client/Minecraft",
            Wanted::Method("getRenderItem"),
        )),
    ),
    ("item_renderer", None),
    ("font_renderer", None),
    ("get_texture_manager", None),
    ("display_width", None),
    ("display_height", None),
    ("render_cloak", None),
    ("do_render_living", None),
    (
        "vis_graph_opaque",
        Some((
            "net/minecraft/client/renderer/chunk/VisGraph",
            Wanted::Method("func_178606_a"),
        )),
    ),
];

const OPTIONAL_1_7_10: &[(&str, Option<(&str, Wanted)>)] = &[
    ("is_current_view_entity", None),
    (
        "update_fov_modifier",
        Some((
            "net/minecraft/client/renderer/EntityRenderer",
            Wanted::Method("updateFovModifierHand"),
        )),
    ),
    ("get_player_info_map", None),
    ("get_game_profile", None),
    (
        "player_info_names",
        Some((
            "net/minecraft/client/network/NetHandlerPlayClient",
            Wanted::Field("playerInfoMap", "Ljava/util/Map;"),
        )),
    ),
    ("hit_block_pos", None),
    ("block_pos_x", None),
    ("block_pos_y", None),
    ("block_pos_z", None),
    (
        "hit_block_x",
        Some((
            "net/minecraft/util/MovingObjectPosition",
            Wanted::Field("blockX", "I"),
        )),
    ),
    (
        "hit_block_y",
        Some((
            "net/minecraft/util/MovingObjectPosition",
            Wanted::Field("blockY", "I"),
        )),
    ),
    (
        "hit_block_z",
        Some((
            "net/minecraft/util/MovingObjectPosition",
            Wanted::Field("blockZ", "I"),
        )),
    ),
    ("storage_data", None),
    (
        "storage_block_lsb",
        Some((
            "net/minecraft/world/chunk/storage/ExtendedBlockStorage",
            Wanted::Field("blockLSBArray", "[B"),
        )),
    ),
    ("get_state_id", None),
    (
        "get_block_metadata",
        Some((
            "net/minecraft/world/World",
            Wanted::Method("getBlockMetadata"),
        )),
    ),
    (
        "y_offset",
        Some(("net/minecraft/entity/Entity", Wanted::Field("yOffset", "F"))),
    ),
    ("is_spectator", None),
    ("scheduled_tasks", None),
    ("jump_upwards_motion", None),
    ("get_block_state", None),
    ("new_block_pos", None),
    ("gl_clear_color", None),
    ("get_render_item", None),
    (
        "item_renderer",
        Some((
            "net/minecraft/client/gui/GuiIngame",
            Wanted::Field(
                "itemRenderer",
                "Lnet/minecraft/client/renderer/entity/RenderItem;",
            ),
        )),
    ),
    (
        "font_renderer",
        Some((
            "net/minecraft/client/Minecraft",
            Wanted::Field("fontRendererObj", "Lnet/minecraft/client/gui/FontRenderer;"),
        )),
    ),
    (
        "get_texture_manager",
        Some((
            "net/minecraft/client/Minecraft",
            Wanted::Method("getTextureManager"),
        )),
    ),
    (
        "display_width",
        Some((
            "net/minecraft/client/Minecraft",
            Wanted::Field("displayWidth", "I"),
        )),
    ),
    (
        "display_height",
        Some((
            "net/minecraft/client/Minecraft",
            Wanted::Field("displayHeight", "I"),
        )),
    ),
    (
        "render_cloak",
        Some((
            "net/minecraft/client/model/ModelBiped",
            Wanted::Method("renderCloak"),
        )),
    ),
    (
        "do_render_living",
        Some((
            "net/minecraft/client/renderer/entity/RendererLivingEntity",
            Wanted::Overload(
                "doRender",
                "(Lnet/minecraft/entity/EntityLivingBase;DDDFF)V",
            ),
        )),
    ),
    ("vis_graph_opaque", None),
];

const MASK_HOOKS_1_8_9: &[(&str, Wanted)] = &[
    (
        "net/minecraft/client/renderer/entity/RendererLivingEntity",
        Wanted::Method("renderModel"),
    ),
    (
        "net/minecraft/client/renderer/entity/RendererLivingEntity",
        Wanted::Method("renderLayers"),
    ),
    (
        "net/minecraft/client/renderer/entity/RenderEntityItem",
        Wanted::Overload("doRender", "(Lnet/minecraft/entity/item/EntityItem;DDDFF)V"),
    ),
];

const MASK_HOOKS_1_7_10: &[(&str, Wanted)] = &[
    (
        "net/minecraft/client/renderer/entity/RendererLivingEntity",
        Wanted::Method("renderModel"),
    ),
    (
        "net/minecraft/client/renderer/entity/RenderPlayer",
        Wanted::Overload(
            "renderEquippedItems",
            "(Lnet/minecraft/client/entity/AbstractClientPlayer;F)V",
        ),
    ),
    (
        "net/minecraft/client/renderer/entity/RenderBiped",
        Wanted::Overload(
            "renderEquippedItems",
            "(Lnet/minecraft/entity/EntityLiving;F)V",
        ),
    ),
    (
        "net/minecraft/client/renderer/ItemRenderer",
        Wanted::Method("renderItem"),
    ),
    (
        "net/minecraft/client/model/ModelBiped",
        Wanted::Method("render"),
    ),
    (
        "net/minecraft/client/renderer/entity/RenderItem",
        Wanted::Overload("doRender", "(Lnet/minecraft/entity/item/EntityItem;DDDFF)V"),
    ),
];

const GLINT_1_8_9: &[(&str, Wanted)] = &[
    (
        "net/minecraft/client/renderer/entity/RenderItem",
        Wanted::Method("renderEffect"),
    ),
    (
        "net/minecraft/client/renderer/entity/layers/LayerArmorBase",
        Wanted::Method("renderGlint"),
    ),
];

const GLINT_1_7_10: &[(&str, Wanted)] = &[(
    "net/minecraft/client/renderer/entity/RenderItem",
    Wanted::Method("renderGlint"),
)];

fn main() {
    let mut output = String::new();

    emit_version(
        &mut output,
        &VersionSpec {
            dir: "mappings/v1_8_9",
            prefix: "V1_8_9",
            namings: &[
                ("NOTCH", Naming::Notch),
                ("SRG", Naming::Srg),
                ("MCP", Naming::Mcp),
                ("CALAMUS", Naming::Calamus),
            ],
            members: MEMBERS_1_8_9,
            optional_members: OPTIONAL_1_8_9,
            passive_packets: PASSIVE_PACKETS_1_8_9,
            mask_hooks: MASK_HOOKS_1_8_9,
            glint_hooks: GLINT_1_8_9,
        },
    );
    emit_version(
        &mut output,
        &VersionSpec {
            dir: "mappings/v1_7_10",
            prefix: "V1_7_10",
            namings: &[
                ("NOTCH", Naming::Notch),
                ("SRG", Naming::Srg),
                ("MCP", Naming::Mcp),
                ("CALAMUS", Naming::Calamus),
            ],
            members: MEMBERS_1_7_10,
            optional_members: OPTIONAL_1_7_10,
            passive_packets: PASSIVE_PACKETS_1_7_10,
            mask_hooks: MASK_HOOKS_1_7_10,
            glint_hooks: GLINT_1_7_10,
        },
    );

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR not set");

    fs::write(Path::new(&out_dir).join("mappings.rs"), output).expect("write mappings.rs");
}

fn emit_version(output: &mut String, version: &VersionSpec) {
    let VersionSpec {
        dir,
        prefix,
        namings,
        members,
        optional_members,
        passive_packets,
        mask_hooks,
        glint_hooks,
    } = *version;

    println!("cargo:rerun-if-changed={dir}/joined.srg");
    println!("cargo:rerun-if-changed={dir}/fields.csv");
    println!("cargo:rerun-if-changed={dir}/methods.csv");

    let mut parsed = parse(dir);

    if namings
        .iter()
        .any(|(_, naming)| matches!(naming, Naming::Calamus))
    {
        println!("cargo:rerun-if-changed={dir}/calamus.tiny");

        parsed.calamus = parse_calamus(&format!("{dir}/calamus.tiny"));
    }

    for &(suffix, naming) in namings {
        output.push_str(&format!(
            "pub(crate) const {prefix}_{suffix}: Mappings = Mappings {{\n"
        ));

        for &(field, class) in COMMON_CLASSES {
            let resolved = resolve_class(&parsed, class, naming);

            output.push_str(&format!("    {field}: {resolved:?},\n"));
        }

        output.push_str("    passive_packets: &[\n");

        for &class in passive_packets {
            let resolved = resolve_class(&parsed, class, naming);

            output.push_str(&format!("        {resolved:?},\n"));
        }

        output.push_str("    ],\n");

        output.push_str("    mask_hooks: &[\n");

        for &(owner, wanted) in mask_hooks {
            let member = parsed.resolve(owner, &wanted, naming);

            output.push_str(&format!(
                "        Member::new({:?}, {:?}, {:?}),\n",
                member.owner, member.name, member.descriptor,
            ));
        }

        output.push_str("    ],\n");

        output.push_str("    glint_hooks: &[\n");

        for &(owner, wanted) in glint_hooks {
            let member = parsed.resolve(owner, &wanted, naming);

            output.push_str(&format!(
                "        Member::new({:?}, {:?}, {:?}),\n",
                member.owner, member.name, member.descriptor,
            ));
        }

        output.push_str("    ],\n");

        for &(field, owner, ref wanted) in COMMON_MEMBERS.iter().chain(members.iter()) {
            let member = parsed.resolve(owner, wanted, naming);

            output.push_str(&format!(
                "    {field}: Member::new({:?}, {:?}, {:?}),\n",
                member.owner, member.name, member.descriptor,
            ));
        }

        for &(field, spec) in optional_members {
            match spec {
                Some((owner, wanted)) => {
                    let member = parsed.resolve(owner, &wanted, naming);

                    output.push_str(&format!(
                        "    {field}: Some(Member::new({:?}, {:?}, {:?})),\n",
                        member.owner, member.name, member.descriptor,
                    ));
                }

                None => output.push_str(&format!("    {field}: None,\n")),
            }
        }

        output.push_str("};\n\n");
    }
}

fn resolve_class(parsed: &Parsed, class: &str, naming: Naming) -> String {
    match naming {
        Naming::Notch => parsed.class_obf(class),
        Naming::Srg | Naming::Mcp => class.replace('/', "."),
        Naming::Calamus => parsed.class_calamus(class),
    }
}

fn parse(dir: &str) -> Parsed {
    let mut parsed = Parsed::default();

    parse_csv(&format!("{dir}/fields.csv"), &mut parsed.mcp_fields);
    parse_csv(&format!("{dir}/methods.csv"), &mut parsed.mcp_methods);

    let srg = fs::read_to_string(format!("{dir}/joined.srg"))
        .unwrap_or_else(|e| panic!("read {dir}/joined.srg: {e}"));

    for line in srg.lines() {
        let mut parts = line.split_whitespace();

        match parts.next() {
            Some("CL:") => {
                let obf = parts.next().unwrap();
                let srg_name = parts.next().unwrap();

                parsed.classes.insert(srg_name.to_string(), obf.to_string());
            }

            Some("FD:") => {
                let (_, obf_name) = parts.next().unwrap().rsplit_once('/').unwrap();
                let (srg_owner, srg_name) = parts.next().unwrap().rsplit_once('/').unwrap();
                let mcp_name = parsed
                    .mcp_fields
                    .get(srg_name)
                    .map(String::as_str)
                    .unwrap_or(srg_name);

                parsed.fields.insert(
                    (srg_owner.to_string(), mcp_name.to_string()),
                    (srg_name.to_string(), obf_name.to_string()),
                );
            }

            Some("MD:") => {
                let (_, obf_name) = parts.next().unwrap().rsplit_once('/').unwrap();
                let _obf_desc = parts.next().unwrap();
                let (srg_owner, srg_name) = parts.next().unwrap().rsplit_once('/').unwrap();
                let srg_desc = parts.next().unwrap();
                let mcp_name = parsed
                    .mcp_methods
                    .get(srg_name)
                    .map(String::as_str)
                    .unwrap_or(srg_name);

                parsed
                    .methods
                    .entry((srg_owner.to_string(), mcp_name.to_string()))
                    .or_default()
                    .push((
                        srg_name.to_string(),
                        obf_name.to_string(),
                        srg_desc.to_string(),
                    ));
            }

            _ => {}
        }
    }

    parsed
}

fn parse_csv(path: &str, out: &mut HashMap<String, String>) {
    let content = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"));

    for line in content.lines().skip(1) {
        let mut cols = line.split(',');

        if let (Some(searge), Some(name)) = (cols.next(), cols.next()) {
            out.insert(searge.to_string(), name.to_string());
        }
    }
}

fn parse_calamus(path: &str) -> Calamus {
    let content = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    let mut calamus = Calamus::default();

    for line in content.lines().skip(1) {
        let columns: Vec<&str> = line.split('\t').collect();

        match columns[..] {
            ["CLASS", obf, name] => {
                calamus.classes.insert(obf.to_string(), name.to_string());
            }

            [kind @ ("FIELD" | "METHOD"), owner, descriptor, obf, name] => {
                let members = if kind == "FIELD" {
                    &mut calamus.fields
                } else {
                    &mut calamus.methods
                };

                members.insert(
                    ObfMember {
                        owner: owner.to_string(),
                        name: obf.to_string(),
                        descriptor: descriptor.to_string(),
                    },
                    name.to_string(),
                );
            }

            _ => panic!("malformed line in {path}: {line}"),
        }
    }

    calamus
}

impl Parsed {
    fn class_obf(&self, srg: &str) -> String {
        self.classes
            .get(srg)
            .unwrap_or_else(|| panic!("missing class {srg} in joined.srg"))
            .replace('/', ".")
    }

    fn class_calamus(&self, srg: &str) -> String {
        let obf = self
            .classes
            .get(srg)
            .unwrap_or_else(|| panic!("missing class {srg} in joined.srg"));

        self.calamus
            .classes
            .get(obf)
            .unwrap_or_else(|| panic!("missing class {srg} ({obf}) in calamus.tiny"))
            .replace('/', ".")
    }

    fn field_calamus(&self, owner: &str, obf_name: &str, srg_desc: &str) -> String {
        let member = ObfMember {
            owner: self.classes[owner].clone(),
            name: obf_name.to_string(),
            descriptor: self.remap_descriptor_to_obf(srg_desc),
        };

        self.calamus
            .fields
            .get(&member)
            .unwrap_or_else(|| panic!("missing field {owner}.{obf_name} in calamus.tiny"))
            .clone()
    }

    fn method_calamus(&self, owner: &str, srg_name: &str, srg_desc: &str) -> String {
        let declared_name = |declaring: &str| {
            self.methods
                .iter()
                .filter(|((owner, _), _)| owner == declaring)
                .flat_map(|(_, overloads)| overloads)
                .filter(|(srg, _, desc)| srg == srg_name && desc == srg_desc)
                .find_map(|(_, obf_name, _)| {
                    self.calamus.methods.get(&ObfMember {
                        owner: self.classes[declaring].clone(),
                        name: obf_name.clone(),
                        descriptor: self.remap_descriptor_to_obf(srg_desc),
                    })
                })
        };

        if let Some(name) = declared_name(owner) {
            return name.clone();
        }

        let overridden_names: BTreeSet<&String> = self
            .classes
            .keys()
            .filter_map(|class| declared_name(class))
            .collect();

        assert!(
            overridden_names.len() == 1,
            "expected one calamus name for {owner}.{srg_name}{srg_desc}, got {overridden_names:?}"
        );

        overridden_names.into_iter().next().unwrap().clone()
    }

    fn remap_descriptor_to_obf(&self, desc: &str) -> String {
        self.remap_descriptor(desc, |class| self.classes.get(class).map(String::as_str))
    }

    fn remap_descriptor_to_calamus(&self, desc: &str) -> String {
        self.remap_descriptor(desc, |class| {
            self.calamus
                .classes
                .get(self.classes.get(class)?)
                .map(String::as_str)
        })
    }

    fn remap_descriptor<'a>(
        &'a self,
        desc: &str,
        rename: impl Fn(&str) -> Option<&'a str>,
    ) -> String {
        let mut out = String::with_capacity(desc.len());
        let bytes = desc.as_bytes();
        let mut i = 0;

        while i < bytes.len() {
            if bytes[i] == b'L' {
                let start = i + 1;
                let end = desc[start..].find(';').expect("unterminated descriptor") + start;

                let class = &desc[start..end];
                let mapped = rename(class).unwrap_or(class);

                out.push('L');
                out.push_str(mapped);
                out.push(';');
                i = end + 1;
            } else {
                out.push(bytes[i] as char);
                i += 1;
            }
        }

        out
    }

    fn resolve(&self, owner: &str, wanted: &Wanted, naming: Naming) -> MemberSpec {
        let resolved_owner = resolve_class(self, owner, naming);
        let resolve_descriptor = |srg_desc: &str| match naming {
            Naming::Notch => self.remap_descriptor_to_obf(srg_desc),
            Naming::Srg | Naming::Mcp => srg_desc.to_string(),
            Naming::Calamus => self.remap_descriptor_to_calamus(srg_desc),
        };

        match wanted {
            Wanted::Field(mcp_name, srg_desc) => {
                let (srg_name, obf_name) = self
                    .fields
                    .get(&(owner.to_string(), (*mcp_name).to_string()))
                    .unwrap_or_else(|| panic!("missing field {owner}.{mcp_name}"));

                let name = match naming {
                    Naming::Notch => obf_name.clone(),
                    Naming::Srg => srg_name.clone(),
                    Naming::Mcp => (*mcp_name).to_string(),
                    Naming::Calamus => self.field_calamus(owner, obf_name, srg_desc),
                };
                let descriptor = resolve_descriptor(srg_desc);

                MemberSpec {
                    owner: resolved_owner,
                    name,
                    descriptor,
                }
            }

            Wanted::Method(mcp_name) => {
                let candidates = self
                    .methods
                    .get(&(owner.to_string(), (*mcp_name).to_string()))
                    .unwrap_or_else(|| panic!("missing method {owner}.{mcp_name}"));
                let unique: BTreeMap<&str, (&str, &str)> = candidates
                    .iter()
                    .map(|(srg, obf, desc)| (desc.as_str(), (srg.as_str(), obf.as_str())))
                    .collect();

                assert!(
                    unique.len() == 1,
                    "ambiguous method {owner}.{mcp_name}: {:?}",
                    unique.keys().collect::<Vec<_>>()
                );

                let (&srg_desc, &(srg_name, obf_name)) = unique.iter().next().unwrap();

                let name = match naming {
                    Naming::Notch => obf_name.to_string(),
                    Naming::Srg => srg_name.to_string(),
                    Naming::Mcp => (*mcp_name).to_string(),
                    Naming::Calamus => self.method_calamus(owner, srg_name, srg_desc),
                };
                let descriptor = resolve_descriptor(srg_desc);

                MemberSpec {
                    owner: resolved_owner,
                    name,
                    descriptor,
                }
            }

            Wanted::Overload(mcp_name, srg_desc) => {
                let candidates = self
                    .methods
                    .get(&(owner.to_string(), (*mcp_name).to_string()))
                    .unwrap_or_else(|| panic!("missing method {owner}.{mcp_name}"));
                let (srg_name, obf_name, _) = candidates
                    .iter()
                    .find(|(_, _, desc)| desc == srg_desc)
                    .unwrap_or_else(|| panic!("missing overload {owner}.{mcp_name}{srg_desc}"));

                let name = match naming {
                    Naming::Notch => obf_name.clone(),
                    Naming::Srg => srg_name.clone(),
                    Naming::Mcp => (*mcp_name).to_string(),
                    Naming::Calamus => self.method_calamus(owner, srg_name, srg_desc),
                };
                let descriptor = resolve_descriptor(srg_desc);

                MemberSpec {
                    owner: resolved_owner,
                    name,
                    descriptor,
                }
            }

            Wanted::Ctor(srg_desc) => {
                let descriptor = resolve_descriptor(srg_desc);

                MemberSpec {
                    owner: resolved_owner,
                    name: "<init>".to_string(),
                    descriptor,
                }
            }
        }
    }
}
