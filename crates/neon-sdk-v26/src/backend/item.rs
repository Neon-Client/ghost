use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    Member, call_bool, call_method, call_object, call_string, elements, field_int, field_object,
    set_field_double, set_field_float,
};
use neon_sdk::{
    BlockPos, CrossbowProjectile, Enchantment, EquipmentSlot, GameVersion, Hand, Handle,
    ItemEnchantment, ItemKind, PotionEffect, Rotation, SdkError, Vec3,
};

use super::ModernBackend;
use crate::{keyboard, mappings::MOJANG};

impl ModernBackend {
    pub(super) fn crosshair_block(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<BlockPos>, SdkError> {
        const ORDINAL: Member = Member::new("java.lang.Enum", "ordinal", "()I");

        env.with_local_frame(8, |env| {
            let hit = field_object(env, minecraft, &MOJANG.client.hit_result)?;

            if hit.is_null() {
                return Ok(None);
            }

            let kind = call_object(env, &hit, &MOJANG.world.hit_type)?;

            if kind.is_null() || call_method(env, &kind, &ORDINAL, &[])?.i()? != 1 {
                return Ok(None);
            }

            let pos = call_object(env, &hit, &MOJANG.world.hit_block_pos)?;

            Ok(Some(BlockPos::new(
                call_method(env, &pos, &MOJANG.world.block_pos_x, &[])?.i()?,
                call_method(env, &pos, &MOJANG.world.block_pos_y, &[])?.i()?,
                call_method(env, &pos, &MOJANG.world.block_pos_z, &[])?.i()?,
            )))
        })
    }

    pub(super) fn player_selected_slot(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<i32, SdkError> {
        env.with_local_frame(4, |env| {
            let inventory = call_object(env, player, &MOJANG.entity.get_inventory)?;

            Ok(call_method(env, &inventory, &MOJANG.entity.selected_slot, &[])?.i()?)
        })
    }

    pub(super) fn player_select_slot(
        &self,
        env: &mut Env,
        player: &JObject,
        slot: i32,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let inventory = call_object(env, player, &MOJANG.entity.get_inventory)?;

            call_method(
                env,
                &inventory,
                &MOJANG.entity.set_selected_slot,
                &[JValue::Int(slot)],
            )?;

            Ok(())
        })
    }

    pub(super) fn player_is_creative(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, player, &MOJANG.entity.is_creative)?)
    }

    pub(super) fn player_hotbar_item(
        &self,
        env: &mut Env,
        player: &JObject,
        slot: i32,
    ) -> Result<Option<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let inventory = call_object(env, player, &MOJANG.entity.get_inventory)?;
            let stack = call_method(
                env,
                &inventory,
                &MOJANG.entity.inventory_item,
                &[JValue::Int(slot)],
            )?
            .l()?;

            if stack.is_null() || call_bool(env, &stack, &MOJANG.entity.item_stack_is_empty)? {
                return Ok(None);
            }

            Ok(Some(env.new_global_ref(stack)?))
        })
    }

    pub(super) fn player_item_use_remaining(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<i32, SdkError> {
        Ok(call_method(
            env,
            player,
            &MOJANG.entity.get_use_item_remaining_ticks,
            &[],
        )?
        .i()?)
    }

    pub(super) fn player_held_item(
        &self,
        env: &mut Env,
        player: &JObject,
        hand: Hand,
    ) -> Result<Option<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let stack = call_object(
                env,
                player,
                match hand {
                    Hand::Main => &MOJANG.entity.get_main_hand_item,
                    Hand::Off => &MOJANG.entity.get_offhand_item,
                },
            )?;

            if stack.is_null() || call_bool(env, &stack, &MOJANG.entity.item_stack_is_empty)? {
                return Ok(None);
            }

            Ok(Some(env.new_global_ref(stack)?))
        })
    }

    pub(super) fn item_kind(&self, env: &mut Env, stack: &JObject) -> Result<ItemKind, SdkError> {
        env.with_local_frame(4, |env| {
            let swords = self
                .classes
                .static_field(env, &MOJANG.entity.item_tags_swords)?
                .l()?;

            if call_method(
                env,
                stack,
                &MOJANG.entity.item_stack_is_tag,
                &[JValue::Object(&swords)],
            )?
            .z()?
            {
                return Ok(ItemKind::Sword);
            }

            let item = call_object(env, stack, &MOJANG.entity.item_stack_get_item)?;

            if item.is_null() {
                return Ok(ItemKind::Other);
            }

            for (class, kind) in [
                ("net.minecraft.world.item.BowItem", ItemKind::Bow),
                ("net.minecraft.world.item.CrossbowItem", ItemKind::Crossbow),
                ("net.minecraft.world.item.TridentItem", ItemKind::Trident),
                (
                    "net.minecraft.world.item.ThrowablePotionItem",
                    ItemKind::SplashPotion,
                ),
                (
                    "net.minecraft.world.item.ExperienceBottleItem",
                    ItemKind::ExperienceBottle,
                ),
                (
                    "net.minecraft.world.item.WindChargeItem",
                    ItemKind::WindCharge,
                ),
                ("net.minecraft.world.item.SnowballItem", ItemKind::Snowball),
                ("net.minecraft.world.item.EggItem", ItemKind::Egg),
                (
                    "net.minecraft.world.item.EnderpearlItem",
                    ItemKind::EnderPearl,
                ),
            ] {
                if self.classes.is_instance(env, &item, class)? {
                    return Ok(kind);
                }
            }

            if self
                .classes
                .is_instance(env, &item, MOJANG.world.block_item_class)?
            {
                return Ok(ItemKind::Block);
            }

            Ok(ItemKind::Other)
        })
    }

    pub(super) fn item_use_duration(
        &self,
        env: &mut Env,
        stack: &JObject,
        user: &JObject,
    ) -> Result<i32, SdkError> {
        Ok(call_method(
            env,
            stack,
            &MOJANG.entity.item_stack_use_duration,
            &[JValue::Object(user)],
        )?
        .i()?)
    }

    pub(super) fn item_crossbow_projectile(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Option<CrossbowProjectile>, SdkError> {
        env.with_local_frame(8, |env| {
            let component = self
                .classes
                .static_field(env, &MOJANG.entity.data_components_charged_projectiles)?
                .l()?;
            let charged = call_method(
                env,
                stack,
                &MOJANG.entity.item_stack_get_component,
                &[JValue::Object(&component)],
            )?
            .l()?;

            if !charged.is_null() {
                let firework = self
                    .classes
                    .static_field(env, &MOJANG.entity.items_firework_rocket)?
                    .l()?;

                if call_method(
                    env,
                    &charged,
                    &MOJANG.entity.charged_projectiles_contains,
                    &[JValue::Object(&firework)],
                )?
                .z()?
                {
                    return Ok(Some(CrossbowProjectile::Firework));
                }
            }

            let is_charged = self
                .classes
                .call_static(
                    env,
                    &MOJANG.entity.crossbow_is_charged,
                    &[JValue::Object(stack)],
                )?
                .z()?;

            Ok(is_charged.then_some(CrossbowProjectile::Arrow))
        })
    }

    pub(super) fn level_block_hardness(
        &self,
        env: &mut Env,
        level: &JObject,
        position: BlockPos,
    ) -> Result<f32, SdkError> {
        env.with_local_frame(4, |env| {
            let (pos, state) = self.block_state(env, level, position)?;

            Ok(call_method(
                env,
                &state,
                &MOJANG.world.state_destroy_speed,
                &[JValue::Object(level), JValue::Object(&pos)],
            )?
            .f()?)
        })
    }

    pub(super) fn item_mining_speed(
        &self,
        env: &mut Env,
        stack: &JObject,
        level: &JObject,
        position: BlockPos,
    ) -> Result<f32, SdkError> {
        env.with_local_frame(4, |env| {
            let (_, state) = self.block_state(env, level, position)?;

            Ok(call_method(
                env,
                stack,
                &MOJANG.entity.item_destroy_speed,
                &[JValue::Object(&state)],
            )?
            .f()?)
        })
    }

    pub(super) fn item_enchantment_level(
        &self,
        env: &mut Env,
        stack: &JObject,
        level: &JObject,
        enchantment: Enchantment,
    ) -> Result<i32, SdkError> {
        env.with_local_frame(8, |env| {
            let registries = call_object(env, level, &MOJANG.entity.registry_access)?;
            let registry_key = self
                .classes
                .static_field(env, &MOJANG.entity.enchantment_registry)?
                .l()?;

            let enchantments = call_method(
                env,
                &registries,
                &MOJANG.entity.lookup_or_throw,
                &[JValue::Object(&registry_key)],
            )?
            .l()?;
            let key = self
                .classes
                .static_field(env, &enchantment_key(enchantment))?
                .l()?;

            let holder = call_method(
                env,
                &enchantments,
                &MOJANG.entity.holder_getter_get,
                &[JValue::Object(&key)],
            )?
            .l()?;

            if !call_bool(env, &holder, &MOJANG.network.optional_is_present)? {
                return Ok(0);
            }

            let holder = call_object(env, &holder, &MOJANG.network.optional_get)?;

            Ok(self
                .classes
                .call_static(
                    env,
                    &MOJANG.entity.item_enchantment_level,
                    &[JValue::Object(&holder), JValue::Object(stack)],
                )?
                .i()?)
        })
    }

    pub(super) fn living_equipment(
        &self,
        env: &mut Env,
        entity: &JObject,
        slot: EquipmentSlot,
    ) -> Result<Option<Handle>, SdkError> {
        if !self
            .classes
            .is_instance(env, entity, "net.minecraft.world.entity.LivingEntity")?
        {
            return Ok(None);
        }

        let slot = match slot {
            EquipmentSlot::MainHand => &MOJANG.entity.equipment_slot_mainhand,
            EquipmentSlot::OffHand => &MOJANG.entity.equipment_slot_offhand,
            EquipmentSlot::Head => &MOJANG.entity.equipment_slot_head,
            EquipmentSlot::Chest => &MOJANG.entity.equipment_slot_chest,
            EquipmentSlot::Legs => &MOJANG.entity.equipment_slot_legs,
            EquipmentSlot::Feet => &MOJANG.entity.equipment_slot_feet,
        };

        env.with_local_frame(4, |env| {
            let slot = self.classes.static_field(env, slot)?.l()?;
            let stack = call_method(
                env,
                entity,
                &MOJANG.entity.get_item_by_slot,
                &[JValue::Object(&slot)],
            )?
            .l()?;

            if stack.is_null() || call_bool(env, &stack, &MOJANG.entity.item_stack_is_empty)? {
                return Ok(None);
            }

            Ok(Some(env.new_global_ref(stack)?))
        })
    }

    pub(super) fn item_count(&self, env: &mut Env, stack: &JObject) -> Result<i32, SdkError> {
        Ok(call_method(env, stack, &MOJANG.entity.item_stack_get_count, &[])?.i()?)
    }

    pub(super) fn item_durability(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Option<f32>, SdkError> {
        if !call_bool(env, stack, &MOJANG.entity.item_stack_is_damageable)? {
            return Ok(None);
        }

        let damage = call_method(env, stack, &MOJANG.entity.item_stack_damage, &[])?.i()?;
        let max_damage = call_method(env, stack, &MOJANG.entity.item_stack_max_damage, &[])?.i()?;

        Ok(Some(1.0 - damage as f32 / max_damage as f32))
    }

    pub(super) fn item_enchantments(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Vec<ItemEnchantment>, SdkError> {
        env.with_local_frame(8, |env| {
            let component = self
                .classes
                .static_field(env, &MOJANG.entity.data_components_enchantments)?
                .l()?;
            let enchantments = call_method(
                env,
                stack,
                &MOJANG.entity.item_stack_get_component,
                &[JValue::Object(&component)],
            )?
            .l()?;

            if enchantments.is_null() {
                return Ok(Vec::new());
            }

            let keys = call_object(env, &enchantments, &MOJANG.entity.item_enchantments_key_set)?;

            if keys.is_null() {
                return Ok(Vec::new());
            }

            let holders = elements(env, &keys)?;
            let mut result = Vec::with_capacity(holders.len());

            for holder in &holders {
                let level = call_method(
                    env,
                    &enchantments,
                    &MOJANG.entity.item_enchantments_get_level,
                    &[JValue::Object(holder)],
                )?
                .i()?;
                let Some(name) = call_string(env, holder, &MOJANG.entity.holder_registered_name)?
                else {
                    continue;
                };
                let id = name
                    .rsplit_once(':')
                    .map_or(name.as_str(), |(_, path)| path)
                    .to_string();

                result.push(ItemEnchantment { id, level });
            }

            Ok(result)
        })
    }

    pub(super) fn item_potion_effects(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Vec<PotionEffect>, SdkError> {
        env.with_local_frame(8, |env| {
            let component = self
                .classes
                .static_field(env, &MOJANG.entity.data_components_potion_contents)?
                .l()?;
            let contents = call_method(
                env,
                stack,
                &MOJANG.entity.item_stack_get_component,
                &[JValue::Object(&component)],
            )?
            .l()?;

            if contents.is_null() {
                return Ok(Vec::new());
            }

            let effects = call_object(env, &contents, &MOJANG.entity.potion_contents_all_effects)?;

            if effects.is_null() {
                return Ok(Vec::new());
            }

            let effects = elements(env, &effects)?;
            let mut result = Vec::with_capacity(effects.len());

            for effect in &effects {
                let amplifier =
                    call_method(env, effect, &MOJANG.entity.effect_instance_amplifier, &[])?.i()?;
                let holder = call_object(env, effect, &MOJANG.entity.effect_instance_effect)?;

                if holder.is_null() {
                    continue;
                }

                let Some(name) = call_string(env, &holder, &MOJANG.entity.holder_registered_name)?
                else {
                    continue;
                };
                let id = name
                    .rsplit_once(':')
                    .map_or(name.as_str(), |(_, path)| path)
                    .to_string();

                result.push(PotionEffect { id, amplifier });
            }

            Ok(result)
        })
    }

    pub(super) fn current_screen<'local>(
        &self,
        env: &mut Env<'local>,
        minecraft: &JObject,
    ) -> Result<Option<JObject<'local>>, SdkError> {
        let gui = field_object(env, minecraft, &MOJANG.client.gui)?;

        if gui.is_null() {
            return Ok(None);
        }

        let screen = call_object(env, &gui, &MOJANG.client.screen)?;

        Ok((!screen.is_null()).then_some(screen))
    }

    fn screen_is(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        class: &'static str,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| match self.current_screen(env, minecraft)? {
            Some(screen) => Ok(self.classes.is_instance(env, &screen, class)?),
            None => Ok(false),
        })
    }

    pub(super) fn is_inventory_open(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        self.screen_is(
            env,
            minecraft,
            "net.minecraft.client.gui.screens.inventory.InventoryScreen",
        )
    }

    pub(super) fn is_container_open(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        self.screen_is(
            env,
            minecraft,
            "net.minecraft.client.gui.screens.inventory.AbstractContainerScreen",
        )
    }

    pub(super) fn open_inventory(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let screen = self.classes.new_object(
                env,
                &MOJANG.entity.new_inventory_screen,
                &[JValue::Object(player)],
            )?;

            call_method(
                env,
                minecraft,
                &MOJANG.entity.set_screen_and_show,
                &[JValue::Object(&screen)],
            )?;

            Ok(())
        })
    }

    pub(super) fn close_container(&self, env: &mut Env, player: &JObject) -> Result<(), SdkError> {
        call_method(
            env,
            player,
            &MOJANG.entity.local_player_close_container,
            &[],
        )?;

        Ok(())
    }

    pub(super) fn hovered_slot(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<i32>, SdkError> {
        env.with_local_frame(8, |env| {
            let Some(screen) = self.current_screen(env, minecraft)? else {
                return Ok(None);
            };

            if !self.classes.is_instance(
                env,
                &screen,
                "net.minecraft.client.gui.screens.inventory.AbstractContainerScreen",
            )? {
                return Ok(None);
            }

            let slot = if self.version == GameVersion::V26_4 {
                let widget = call_object(
                    env,
                    &screen,
                    &MOJANG.entity.container_screen_get_hovered_slot,
                )?;

                if widget.is_null() {
                    return Ok(None);
                }

                call_object(env, &widget, &MOJANG.entity.slot_widget_slot)?
            } else {
                field_object(env, &screen, &MOJANG.entity.container_screen_hovered_slot)?
            };

            if slot.is_null() {
                return Ok(None);
            }

            Ok(Some(field_int(env, &slot, &MOJANG.entity.slot_index)?))
        })
    }

    pub(super) fn click_slot(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
        slot: i32,
        button: i32,
        quick_move: bool,
    ) -> Result<(), SdkError> {
        env.with_local_frame(8, |env| {
            let game_mode = field_object(env, minecraft, &MOJANG.client.game_mode)?;
            let menu = field_object(env, player, &MOJANG.entity.player_container_menu)?;

            if game_mode.is_null() || menu.is_null() {
                return Ok(());
            }

            let container_id = field_int(env, &menu, &MOJANG.entity.container_menu_id)?;
            let input = self
                .classes
                .static_field(
                    env,
                    if quick_move {
                        &MOJANG.entity.container_input_quick_move
                    } else {
                        &MOJANG.entity.container_input_pickup
                    },
                )?
                .l()?;

            call_method(
                env,
                &game_mode,
                &MOJANG.entity.handle_container_input,
                &[
                    JValue::Int(container_id),
                    JValue::Int(slot),
                    JValue::Int(button),
                    JValue::Object(&input),
                    JValue::Object(player),
                ],
            )?;

            Ok(())
        })
    }

    pub(super) fn is_shift_held(&self, env: &mut Env) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let minecraft = self.minecraft_local(env)?;

            for key in [
                &MOJANG.entity.key_left_shift,
                &MOJANG.entity.key_right_shift,
            ] {
                let code = self.classes.static_field(env, key)?.i()?;

                if keyboard::is_down(env, &self.classes, self.version, &minecraft, code)? {
                    return Ok(true);
                }
            }

            Ok(false)
        })
    }

    pub(super) fn create_camera_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
    ) -> Result<Handle, SdkError> {
        env.with_local_frame(8, |env| {
            let level = field_object(env, minecraft, &MOJANG.client.level)?;
            let profile = call_object(env, player, &MOJANG.entity.player_game_profile)?;

            let camera = self.classes.new_object(
                env,
                &MOJANG.entity.new_remote_player,
                &[JValue::Object(&level), JValue::Object(&profile)],
            )?;

            Ok(env.new_global_ref(camera)?)
        })
    }

    pub(super) fn set_view_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        entity: &JObject,
    ) -> Result<(), SdkError> {
        call_method(
            env,
            minecraft,
            &MOJANG.entity.set_camera_entity,
            &[JValue::Object(entity)],
        )?;

        Ok(())
    }

    pub(super) fn entity_set_view_state(
        &self,
        env: &mut Env,
        entity: &JObject,
        previous: Vec3,
        current: Vec3,
        previous_rotation: Rotation,
        rotation: Rotation,
    ) -> Result<(), SdkError> {
        call_method(
            env,
            entity,
            &MOJANG.entity.entity_set_pos_raw,
            &[
                JValue::Double(current.x),
                JValue::Double(current.y),
                JValue::Double(current.z),
            ],
        )?;

        for (field, value) in [
            (&MOJANG.entity.entity_xo, previous.x),
            (&MOJANG.entity.entity_yo, previous.y),
            (&MOJANG.entity.entity_zo, previous.z),
            (&MOJANG.entity.entity_x_old, previous.x),
            (&MOJANG.entity.entity_y_old, previous.y),
            (&MOJANG.entity.entity_z_old, previous.z),
        ] {
            set_field_double(env, entity, field, value)?;
        }

        call_method(
            env,
            entity,
            &MOJANG.entity.entity_set_y_rot,
            &[JValue::Float(rotation.yaw)],
        )?;
        call_method(
            env,
            entity,
            &MOJANG.entity.entity_set_x_rot,
            &[JValue::Float(rotation.pitch)],
        )?;
        set_field_float(
            env,
            entity,
            &MOJANG.entity.entity_y_rot_o,
            previous_rotation.yaw,
        )?;
        set_field_float(
            env,
            entity,
            &MOJANG.entity.entity_x_rot_o,
            previous_rotation.pitch,
        )?;

        Ok(())
    }

    fn block_state<'local>(
        &self,
        env: &mut Env<'local>,
        level: &JObject,
        position: BlockPos,
    ) -> Result<(JObject<'local>, JObject<'local>), SdkError> {
        let pos = self.classes.new_object(
            env,
            &MOJANG.world.new_block_pos,
            &[
                JValue::Int(position.x),
                JValue::Int(position.y),
                JValue::Int(position.z),
            ],
        )?;
        let state = call_method(
            env,
            level,
            &MOJANG.world.get_block_state,
            &[JValue::Object(&pos)],
        )?
        .l()?;

        Ok((pos, state))
    }
}

fn enchantment_key(enchantment: Enchantment) -> Member {
    Member::new(
        "net.minecraft.world.item.enchantment.Enchantments",
        match enchantment {
            Enchantment::Protection => "PROTECTION",
            Enchantment::Sharpness => "SHARPNESS",
            Enchantment::Knockback => "KNOCKBACK",
            Enchantment::FireAspect => "FIRE_ASPECT",
            Enchantment::Efficiency => "EFFICIENCY",
            Enchantment::Unbreaking => "UNBREAKING",
            Enchantment::Power => "POWER",
            Enchantment::Punch => "PUNCH",
        },
        "Lnet/minecraft/resources/ResourceKey;",
    )
}
