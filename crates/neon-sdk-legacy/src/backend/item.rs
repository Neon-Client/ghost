use jni::{
    Env, JValue,
    objects::{JObject, JObjectArray},
};
use neon_jvm::{
    Member, call_bool, call_method, call_object, elements, field_bool, field_int, field_object,
    java_string, set_field_int,
};
use neon_sdk::{
    BlockPos, CrossbowProjectile, Enchantment, EquipmentSlot, Hand, Handle, ItemEnchantment,
    ItemKind, PotionEffect, SdkError,
};

use super::LegacyBackend;

impl LegacyBackend {
    pub(super) fn crosshair_block(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<BlockPos>, SdkError> {
        const ORDINAL: Member = Member::new("java.lang.Enum", "ordinal", "()I");

        env.with_local_frame(8, |env| {
            let hit = field_object(env, minecraft, &self.mappings.object_mouse_over)?;

            if hit.is_null() {
                return Ok(None);
            }

            let kind = field_object(env, &hit, &self.mappings.type_of_hit)?;

            if kind.is_null() || call_method(env, &kind, &ORDINAL, &[])?.i()? != 1 {
                return Ok(None);
            }

            if let (Some(hit_block_pos), Some(x), Some(y), Some(z)) = (
                &self.mappings.hit_block_pos,
                &self.mappings.block_pos_x,
                &self.mappings.block_pos_y,
                &self.mappings.block_pos_z,
            ) {
                let pos = call_object(env, &hit, hit_block_pos)?;

                return Ok(Some(BlockPos::new(
                    call_method(env, &pos, x, &[])?.i()?,
                    call_method(env, &pos, y, &[])?.i()?,
                    call_method(env, &pos, z, &[])?.i()?,
                )));
            }

            Ok(Some(BlockPos::new(
                field_int(env, &hit, self.mappings.hit_block_x.as_ref().unwrap())?,
                field_int(env, &hit, self.mappings.hit_block_y.as_ref().unwrap())?,
                field_int(env, &hit, self.mappings.hit_block_z.as_ref().unwrap())?,
            )))
        })
    }

    pub(super) fn player_selected_slot(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<i32, SdkError> {
        env.with_local_frame(4, |env| {
            let inventory = field_object(env, player, &self.mappings.inventory)?;

            Ok(field_int(env, &inventory, &self.mappings.current_item)?)
        })
    }

    pub(super) fn player_select_slot(
        &self,
        env: &mut Env,
        player: &JObject,
        slot: i32,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let inventory = field_object(env, player, &self.mappings.inventory)?;

            set_field_int(env, &inventory, &self.mappings.current_item, slot)?;

            Ok(())
        })
    }

    pub(super) fn player_is_creative(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let capabilities = field_object(env, player, &self.mappings.capabilities)?;

            Ok(field_bool(
                env,
                &capabilities,
                &self.mappings.is_creative_mode,
            )?)
        })
    }

    pub(super) fn player_hotbar_item(
        &self,
        env: &mut Env,
        player: &JObject,
        slot: i32,
    ) -> Result<Option<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let inventory = field_object(env, player, &self.mappings.inventory)?;
            let stacks = field_object(env, &inventory, &self.mappings.main_inventory)?;
            let stacks = env.cast_local::<JObjectArray>(stacks)?;
            let stack = stacks.get_element(env, slot as usize)?;

            if stack.is_null() {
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
        Ok(call_method(env, player, &self.mappings.item_in_use_count, &[])?.i()?)
    }

    pub(super) fn player_held_item(
        &self,
        env: &mut Env,
        player: &JObject,
        hand: Hand,
    ) -> Result<Option<Handle>, SdkError> {
        if hand == Hand::Off {
            return Ok(None);
        }

        env.with_local_frame(4, |env| {
            let stack = call_object(env, player, &self.mappings.get_held_item)?;

            if stack.is_null() {
                return Ok(None);
            }

            Ok(Some(env.new_global_ref(stack)?))
        })
    }

    pub(super) fn item_kind(&self, env: &mut Env, stack: &JObject) -> Result<ItemKind, SdkError> {
        env.with_local_frame(4, |env| {
            let item = call_object(env, stack, &self.mappings.get_stack_item)?;

            if item.is_null() {
                return Ok(ItemKind::Other);
            }

            if self
                .classes
                .is_instance(env, &item, self.mappings.item_potion_class)?
            {
                let metadata = call_method(env, stack, &self.mappings.stack_metadata, &[])?.i()?;
                let splash = self
                    .classes
                    .call_static(
                        env,
                        &self.mappings.is_splash_potion,
                        &[JValue::Int(metadata)],
                    )?
                    .z()?;

                return Ok(if splash {
                    ItemKind::SplashPotion
                } else {
                    ItemKind::Other
                });
            }

            for (class, kind) in [
                (self.mappings.item_sword_class, ItemKind::Sword),
                (self.mappings.item_bow_class, ItemKind::Bow),
                (
                    self.mappings.item_exp_bottle_class,
                    ItemKind::ExperienceBottle,
                ),
                (self.mappings.item_snowball_class, ItemKind::Snowball),
                (self.mappings.item_egg_class, ItemKind::Egg),
                (self.mappings.item_ender_pearl_class, ItemKind::EnderPearl),
            ] {
                if self.classes.is_instance(env, &item, class)? {
                    return Ok(kind);
                }
            }

            let block = self.classes.call_static_object(
                env,
                &self.mappings.block_from_item,
                &[JValue::Object(&item)],
            )?;

            if !block.is_null()
                && self
                    .classes
                    .call_static(
                        env,
                        &self.mappings.get_id_from_block,
                        &[JValue::Object(&block)],
                    )?
                    .i()?
                    != 0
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
        _user: &JObject,
    ) -> Result<i32, SdkError> {
        env.with_local_frame(4, |env| {
            let item = call_object(env, stack, &self.mappings.get_stack_item)?;

            if item.is_null() {
                return Ok(0);
            }

            Ok(call_method(
                env,
                &item,
                &self.mappings.max_item_use_duration,
                &[JValue::Object(stack)],
            )?
            .i()?)
        })
    }

    pub(super) fn item_crossbow_projectile(
        &self,
        _env: &mut Env,
        _stack: &JObject,
    ) -> Result<Option<CrossbowProjectile>, SdkError> {
        Ok(None)
    }

    pub(super) fn level_block_hardness(
        &self,
        env: &mut Env,
        level: &JObject,
        position: BlockPos,
    ) -> Result<f32, SdkError> {
        env.with_local_frame(8, |env| {
            if let (Some(new_pos), Some(get_state)) =
                (&self.mappings.new_block_pos, &self.mappings.get_block_state)
            {
                let pos = self.classes.new_object(
                    env,
                    new_pos,
                    &[
                        JValue::Double(f64::from(position.x)),
                        JValue::Double(f64::from(position.y)),
                        JValue::Double(f64::from(position.z)),
                    ],
                )?;
                let state = call_method(env, level, get_state, &[JValue::Object(&pos)])?.l()?;
                let block = call_object(env, &state, &self.mappings.get_block)?;

                return Ok(call_method(
                    env,
                    &block,
                    &self.mappings.block_hardness,
                    &[JValue::Object(level), JValue::Object(&pos)],
                )?
                .f()?);
            }

            let block = self.block_at(env, level, position)?;

            Ok(call_method(
                env,
                &block,
                &self.mappings.block_hardness,
                &[
                    JValue::Object(level),
                    JValue::Int(position.x),
                    JValue::Int(position.y),
                    JValue::Int(position.z),
                ],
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
        env.with_local_frame(8, |env| {
            let block = self.block_at(env, level, position)?;

            Ok(call_method(
                env,
                stack,
                &self.mappings.stack_strength,
                &[JValue::Object(&block)],
            )?
            .f()?)
        })
    }

    pub(super) fn item_enchantment_level(
        &self,
        env: &mut Env,
        stack: &JObject,
        enchantment: Enchantment,
    ) -> Result<i32, SdkError> {
        let id = match enchantment {
            Enchantment::Protection => 0,
            Enchantment::Sharpness => 16,
            Enchantment::Knockback => 19,
            Enchantment::FireAspect => 20,
            Enchantment::Efficiency => 32,
            Enchantment::Unbreaking => 34,
            Enchantment::Power => 48,
            Enchantment::Punch => 49,
        };

        Ok(self
            .classes
            .call_static(
                env,
                &self.mappings.enchantment_level,
                &[JValue::Int(id), JValue::Object(stack)],
            )?
            .i()?)
    }

    pub(super) fn living_equipment(
        &self,
        env: &mut Env,
        entity: &JObject,
        slot: EquipmentSlot,
    ) -> Result<Option<Handle>, SdkError> {
        let index = match slot {
            EquipmentSlot::MainHand => 0,
            EquipmentSlot::OffHand => return Ok(None),
            EquipmentSlot::Feet => 1,
            EquipmentSlot::Legs => 2,
            EquipmentSlot::Chest => 3,
            EquipmentSlot::Head => 4,
        };

        if !self
            .classes
            .is_instance(env, entity, self.mappings.living_class)?
        {
            return Ok(None);
        }

        env.with_local_frame(4, |env| {
            let stack = call_method(
                env,
                entity,
                &self.mappings.get_equipment_in_slot,
                &[JValue::Int(index)],
            )?
            .l()?;

            if stack.is_null() {
                return Ok(None);
            }

            Ok(Some(env.new_global_ref(stack)?))
        })
    }

    pub(super) fn item_count(&self, env: &mut Env, stack: &JObject) -> Result<i32, SdkError> {
        Ok(field_int(env, stack, &self.mappings.stack_size)?)
    }

    pub(super) fn item_durability(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Option<f32>, SdkError> {
        if !call_bool(env, stack, &self.mappings.stack_is_damageable)? {
            return Ok(None);
        }

        let damage = call_method(env, stack, &self.mappings.stack_metadata, &[])?.i()?;
        let max_damage = call_method(env, stack, &self.mappings.stack_max_damage, &[])?.i()?;

        Ok(Some(1.0 - damage as f32 / max_damage as f32))
    }

    pub(super) fn item_enchantments(
        &self,
        env: &mut Env,
        stack: &JObject,
    ) -> Result<Vec<ItemEnchantment>, SdkError> {
        env.with_local_frame(16, |env| {
            let list = call_object(env, stack, &self.mappings.enchantment_tag_list)?;

            if list.is_null() {
                return Ok(Vec::new());
            }

            let count = call_method(env, &list, &self.mappings.tag_list_count, &[])?.i()?;
            let id_key = java_string(env, "id")?;
            let level_key = java_string(env, "lvl")?;
            let mut result = Vec::with_capacity(count.max(0) as usize);

            for index in 0..count {
                let entry = env.with_local_frame(4, |env| -> Result<_, SdkError> {
                    let tag = call_method(
                        env,
                        &list,
                        &self.mappings.tag_list_compound_at,
                        &[JValue::Int(index)],
                    )?
                    .l()?;

                    if tag.is_null() {
                        return Ok(None);
                    }

                    let id = call_method(
                        env,
                        &tag,
                        &self.mappings.compound_get_short,
                        &[JValue::Object(&id_key)],
                    )?
                    .s()?;
                    let level = call_method(
                        env,
                        &tag,
                        &self.mappings.compound_get_short,
                        &[JValue::Object(&level_key)],
                    )?
                    .s()?;

                    Ok(Some((id, level)))
                })?;

                if let Some((id, level)) = entry {
                    result.push(ItemEnchantment {
                        id: legacy_enchantment_name(id),
                        level: i32::from(level),
                    });
                }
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
            let item = call_object(env, stack, &self.mappings.get_stack_item)?;

            if item.is_null()
                || !self
                    .classes
                    .is_instance(env, &item, self.mappings.item_potion_class)?
            {
                return Ok(Vec::new());
            }

            let list = call_method(
                env,
                &item,
                &self.mappings.potion_get_effects,
                &[JValue::Object(stack)],
            )?
            .l()?;

            if list.is_null() {
                return Ok(Vec::new());
            }

            let effects = elements(env, &list)?;
            let mut result = Vec::with_capacity(effects.len());

            for effect in &effects {
                let id = call_method(env, effect, &self.mappings.potion_effect_id, &[])?.i()?;
                let amplifier =
                    call_method(env, effect, &self.mappings.potion_effect_amplifier, &[])?.i()?;

                result.push(PotionEffect {
                    id: legacy_potion_name(id),
                    amplifier,
                });
            }

            Ok(result)
        })
    }

    pub(super) fn is_inventory_open(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        self.screen_is(env, minecraft, self.mappings.gui_inventory_class)
    }

    pub(super) fn is_container_open(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        self.screen_is(env, minecraft, self.mappings.gui_container_class)
    }

    fn screen_is(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        class: &'static str,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let screen = field_object(env, minecraft, &self.mappings.current_screen)?;

            Ok(!screen.is_null() && self.classes.is_instance(env, &screen, class)?)
        })
    }

    pub(super) fn open_inventory(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
    ) -> Result<(), SdkError> {
        env.with_local_frame(8, |env| {
            let queue = field_object(env, player, &self.mappings.send_queue)?;

            if !queue.is_null() {
                let state = self
                    .classes
                    .static_field(env, &self.mappings.open_inventory_status)?
                    .l()?;
                let packet = self.classes.new_object(
                    env,
                    &self.mappings.new_client_status,
                    &[JValue::Object(&state)],
                )?;

                call_method(
                    env,
                    &queue,
                    &self.mappings.add_to_send_queue,
                    &[JValue::Object(&packet)],
                )?;
            }

            let screen = self.classes.new_object(
                env,
                &self.mappings.new_gui_inventory,
                &[JValue::Object(player)],
            )?;

            call_method(
                env,
                minecraft,
                &self.mappings.display_gui_screen,
                &[JValue::Object(&screen)],
            )?;

            Ok(())
        })
    }

    pub(super) fn close_container(&self, env: &mut Env, player: &JObject) -> Result<(), SdkError> {
        call_method(env, player, &self.mappings.close_screen, &[])?;

        Ok(())
    }

    pub(super) fn hovered_slot(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<i32>, SdkError> {
        env.with_local_frame(4, |env| {
            let screen = field_object(env, minecraft, &self.mappings.current_screen)?;

            if screen.is_null()
                || !self
                    .classes
                    .is_instance(env, &screen, self.mappings.gui_container_class)?
            {
                return Ok(None);
            }

            let slot = field_object(env, &screen, &self.mappings.gui_hovered_slot)?;

            if slot.is_null() {
                return Ok(None);
            }

            Ok(Some(field_int(env, &slot, &self.mappings.slot_number)?))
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
            let controller = field_object(env, minecraft, &self.mappings.player_controller)?;
            let container = field_object(env, player, &self.mappings.open_container)?;

            if controller.is_null() || container.is_null() {
                return Ok(());
            }

            let window_id = field_int(env, &container, &self.mappings.container_window_id)?;

            call_method(
                env,
                &controller,
                &self.mappings.window_click,
                &[
                    JValue::Int(window_id),
                    JValue::Int(slot),
                    JValue::Int(button),
                    JValue::Int(i32::from(quick_move)),
                    JValue::Object(player),
                ],
            )?;

            Ok(())
        })
    }

    fn block_at<'local>(
        &self,
        env: &mut Env<'local>,
        level: &JObject,
        position: BlockPos,
    ) -> Result<JObject<'local>, SdkError> {
        if let (Some(new_pos), Some(get_state)) =
            (&self.mappings.new_block_pos, &self.mappings.get_block_state)
        {
            let pos = self.classes.new_object(
                env,
                new_pos,
                &[
                    JValue::Double(f64::from(position.x)),
                    JValue::Double(f64::from(position.y)),
                    JValue::Double(f64::from(position.z)),
                ],
            )?;
            let state = call_method(env, level, get_state, &[JValue::Object(&pos)])?.l()?;

            return Ok(call_object(env, &state, &self.mappings.get_block)?);
        }

        Ok(call_method(
            env,
            level,
            &self.mappings.get_block,
            &[
                JValue::Int(position.x),
                JValue::Int(position.y),
                JValue::Int(position.z),
            ],
        )?
        .l()?)
    }
}

fn legacy_enchantment_name(id: i16) -> String {
    let name = match id {
        0 => "protection",
        1 => "fire_protection",
        2 => "feather_falling",
        3 => "blast_protection",
        4 => "projectile_protection",
        5 => "respiration",
        6 => "aqua_affinity",
        7 => "thorns",
        8 => "depth_strider",
        16 => "sharpness",
        17 => "smite",
        18 => "bane_of_arthropods",
        19 => "knockback",
        20 => "fire_aspect",
        21 => "looting",
        32 => "efficiency",
        33 => "silk_touch",
        34 => "unbreaking",
        35 => "fortune",
        48 => "power",
        49 => "punch",
        50 => "flame",
        51 => "infinity",
        61 => "luck_of_the_sea",
        62 => "lure",
        other => return format!("unknown_{other}"),
    };

    name.to_string()
}

fn legacy_potion_name(id: i32) -> String {
    let name = match id {
        1 => "speed",
        2 => "slowness",
        3 => "haste",
        4 => "mining_fatigue",
        5 => "strength",
        6 => "instant_health",
        7 => "instant_damage",
        8 => "jump_boost",
        9 => "nausea",
        10 => "regeneration",
        11 => "resistance",
        12 => "fire_resistance",
        13 => "water_breathing",
        14 => "invisibility",
        15 => "blindness",
        16 => "night_vision",
        17 => "hunger",
        18 => "weakness",
        19 => "poison",
        20 => "wither",
        21 => "health_boost",
        22 => "absorption",
        23 => "saturation",
        other => return format!("unknown_{other}"),
    };

    name.to_string()
}
