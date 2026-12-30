use std::collections::HashMap;

use jni::{
    Env, JValue,
    objects::{JObject, JObjectArray},
};
use neon_jvm::{
    Member, call_bool, call_method, call_object, call_string, elements, field_int, field_object,
};
use neon_sdk::{Aabb, Bed, Block, BlockKind, BlockPos, BlockState, Handle, SdkError, Vec3};

use super::ModernBackend;
use crate::{camera, mappings::MOJANG, movement};

const ENUM_ORDINAL: Member = Member::new("java.lang.Enum", "ordinal", "()I");

#[derive(Clone, Copy)]
struct BedHalf {
    is_head: bool,
    step: [i32; 2],
}

impl ModernBackend {
    pub(super) fn level(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        self.optional_field(env, minecraft, &MOJANG.client.level)
    }

    pub(super) fn level_entities(
        &self,
        env: &mut Env,
        level: &JObject,
    ) -> Result<Vec<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let entities = call_object(env, level, &MOJANG.world.entities_for_rendering)?;

            Ok(elements(env, &entities)?)
        })
    }

    pub(super) fn level_players(
        &self,
        env: &mut Env,
        level: &JObject,
    ) -> Result<Vec<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let players = call_object(env, level, &MOJANG.world.players)?;

            Ok(elements(env, &players)?)
        })
    }

    pub(super) fn level_collisions(
        &self,
        env: &mut Env,
        level: &JObject,
        entity: &JObject,
        area: Aabb,
    ) -> Result<Vec<Aabb>, SdkError> {
        movement::collisions(env, &self.classes, level, entity, area)
    }

    pub(super) fn level_friction(
        &self,
        env: &mut Env,
        level: &JObject,
        position: Vec3,
    ) -> Result<f32, SdkError> {
        movement::friction(env, &self.classes, level, position)
    }

    pub(super) fn level_clip_blocks(
        &self,
        env: &mut Env,
        level: &JObject,
        entity: &JObject,
        from: Vec3,
        to: Vec3,
    ) -> Result<Option<Vec3>, SdkError> {
        env.with_local_frame(16, |env| {
            let start = self.classes.new_object(
                env,
                &MOJANG.world.new_vec,
                &[
                    JValue::Double(from.x),
                    JValue::Double(from.y),
                    JValue::Double(from.z),
                ],
            )?;
            let end = self.classes.new_object(
                env,
                &MOJANG.world.new_vec,
                &[
                    JValue::Double(to.x),
                    JValue::Double(to.y),
                    JValue::Double(to.z),
                ],
            )?;
            let block_mode = self
                .classes
                .static_field(env, &MOJANG.world.clip_block_collider)?
                .l()?;
            let fluid_mode = self
                .classes
                .static_field(env, &MOJANG.world.clip_fluid_none)?
                .l()?;

            let context = self.classes.new_object(
                env,
                &MOJANG.world.new_clip_context,
                &[
                    JValue::Object(&start),
                    JValue::Object(&end),
                    JValue::Object(&block_mode),
                    JValue::Object(&fluid_mode),
                    JValue::Object(entity),
                ],
            )?;
            let hit =
                call_method(env, level, &MOJANG.world.clip, &[JValue::Object(&context)])?.l()?;

            if hit.is_null() {
                return Ok(None);
            }

            let kind = call_object(env, &hit, &MOJANG.world.hit_type)?;
            let ordinal = call_method(
                env,
                &kind,
                &Member::new("java.lang.Enum", "ordinal", "()I"),
                &[],
            )?
            .i()?;

            if ordinal == 0 {
                return Ok(None);
            }

            let location = call_object(env, &hit, &MOJANG.world.hit_location)?;

            Ok(Some(camera::vector(env, &location)?))
        })
    }

    pub(super) fn level_is_liquid(
        &self,
        env: &mut Env,
        level: &JObject,
        position: Vec3,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(8, |env| {
            let pos = self.classes.call_static_object(
                env,
                &MOJANG.world.block_pos_containing,
                &[
                    JValue::Double(position.x),
                    JValue::Double(position.y),
                    JValue::Double(position.z),
                ],
            )?;
            let state = call_method(
                env,
                level,
                &MOJANG.world.get_block_state,
                &[JValue::Object(&pos)],
            )?
            .l()?;

            Ok(call_bool(env, &state, &MOJANG.world.block_state_liquid)?)
        })
    }

    pub(super) fn level_entity(
        &self,
        env: &mut Env,
        level: &JObject,
        id: i32,
    ) -> Result<Option<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let entity =
                call_method(env, level, &MOJANG.world.get_entity, &[JValue::Int(id)])?.l()?;

            if entity.is_null() {
                return Ok(None);
            }

            Ok(Some(env.new_global_ref(entity)?))
        })
    }

    pub(super) fn level_chunks(
        &self,
        env: &mut Env,
        level: &JObject,
    ) -> Result<Vec<Handle>, SdkError> {
        const LENGTH: Member = Member::new(
            "java.util.concurrent.atomic.AtomicReferenceArray",
            "length",
            "()I",
        );
        const GET: Member = Member::new(
            "java.util.concurrent.atomic.AtomicReferenceArray",
            "get",
            "(I)Ljava/lang/Object;",
        );

        env.with_local_frame(8, |env| {
            let source = call_object(env, level, &MOJANG.world.chunk_source)?;
            let storage = field_object(env, &source, &MOJANG.world.chunk_storage)?;
            let chunks = field_object(env, &storage, &MOJANG.world.storage_chunks)?;
            let length = call_method(env, &chunks, &LENGTH, &[])?.i()?;

            let mut loaded = Vec::new();

            for index in 0..length {
                let chunk = call_method(env, &chunks, &GET, &[JValue::Int(index)])?.l()?;

                if !chunk.is_null() {
                    loaded.push(env.new_global_ref(&chunk)?);
                }

                env.delete_local_ref(chunk);
            }

            Ok(loaded)
        })
    }

    pub(super) fn level_block_state(
        &self,
        env: &mut Env,
        level: &JObject,
        position: BlockPos,
    ) -> Result<BlockState, SdkError> {
        env.with_local_frame(4, |env| {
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

            Ok(BlockState(self.state_id(env, &state)?))
        })
    }

    pub(super) fn chunk_beds(&self, env: &mut Env, chunk: &JObject) -> Result<Vec<Bed>, SdkError> {
        env.with_local_frame(16, |env| {
            let predicate = self.bed_predicate(env)?;
            let sections = call_object(env, chunk, &MOJANG.world.chunk_sections)?;
            let sections = env.cast_local::<JObjectArray>(sections)?;
            let pos = call_object(env, chunk, &MOJANG.world.chunk_pos)?;

            let base_x = field_int(env, &pos, &MOJANG.world.chunk_pos_x)? * 16;
            let base_z = field_int(env, &pos, &MOJANG.world.chunk_pos_z)? * 16;
            let min_section = call_method(env, chunk, &MOJANG.world.min_section_y, &[])?.i()?;

            let mut halves = HashMap::new();
            let mut beds = Vec::new();

            for index in 0..sections.len(env)? {
                let section = sections.get_element(env, index)?;

                if section.is_null() {
                    continue;
                }

                let has_beds = !call_bool(env, &section, &MOJANG.world.section_has_only_air)?
                    && call_method(
                        env,
                        &section,
                        &MOJANG.world.section_maybe_has,
                        &[JValue::Object(predicate)],
                    )?
                    .z()?;

                if has_beds {
                    let base_y = (min_section + index as i32) * 16;

                    self.section_beds(
                        env,
                        &section,
                        BlockPos::new(base_x, base_y, base_z),
                        &mut halves,
                        &mut beds,
                    )?;
                }

                env.delete_local_ref(section);
            }

            Ok(beds)
        })
    }

    pub(super) fn block(&self, env: &mut Env, state: BlockState) -> Result<Block, SdkError> {
        env.with_local_frame(8, |env| {
            let state = self.classes.call_static_object(
                env,
                &MOJANG.world.state_by_id,
                &[JValue::Int(state.0)],
            )?;
            let block = call_object(env, &state, &MOJANG.world.get_block)?;
            let name =
                call_string(env, &block, &MOJANG.world.block_description_id)?.unwrap_or_default();

            Ok(Block {
                kind: block_kind(name.rsplit('.').next().unwrap_or(&name)),
                name,
            })
        })
    }

    pub(super) fn block_item(&self, env: &mut Env, state: BlockState) -> Result<Handle, SdkError> {
        env.with_local_frame(8, |env| {
            let state = self.classes.call_static_object(
                env,
                &MOJANG.world.state_by_id,
                &[JValue::Int(state.0)],
            )?;
            let block = call_object(env, &state, &MOJANG.world.get_block)?;
            let stack = self.classes.new_object(
                env,
                &MOJANG.world.new_block_stack,
                &[JValue::Object(&block)],
            )?;

            Ok(env.new_global_ref(stack)?)
        })
    }

    fn section_beds(
        &self,
        env: &mut Env,
        section: &JObject,
        base: BlockPos,
        halves: &mut HashMap<i32, Option<BedHalf>>,
        beds: &mut Vec<Bed>,
    ) -> Result<(), SdkError> {
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    let state = call_method(
                        env,
                        section,
                        &MOJANG.world.section_block_state,
                        &[JValue::Int(x), JValue::Int(y), JValue::Int(z)],
                    )?
                    .l()?;
                    let id = self.state_id(env, &state)?;

                    let half = match halves.get(&id) {
                        Some(half) => *half,

                        None => {
                            let half = self.bed_half(env, &state)?;

                            halves.insert(id, half);
                            half
                        }
                    };

                    env.delete_local_ref(state);

                    if let Some(BedHalf {
                        is_head: true,
                        step,
                    }) = half
                    {
                        let head = base.offset(x, y, z);

                        beds.push(Bed {
                            head,
                            foot: head.offset(-step[0], 0, -step[1]),
                        });
                    }
                }
            }
        }

        Ok(())
    }

    fn bed_half(&self, env: &mut Env, state: &JObject) -> Result<Option<BedHalf>, SdkError> {
        env.with_local_frame(8, |env| {
            let block = call_object(env, state, &MOJANG.world.get_block)?;

            if !self
                .classes
                .is_instance(env, &block, MOJANG.world.bed_block_class)?
            {
                return Ok(None);
            }

            let part_property = self
                .classes
                .static_field(env, &MOJANG.world.bed_part)?
                .l()?;
            let facing_property = self
                .classes
                .static_field(env, &MOJANG.world.horizontal_facing)?
                .l()?;
            let part = call_method(
                env,
                state,
                &MOJANG.world.state_value,
                &[JValue::Object(&part_property)],
            )?
            .l()?;
            let facing = call_method(
                env,
                state,
                &MOJANG.world.state_value,
                &[JValue::Object(&facing_property)],
            )?
            .l()?;

            Ok(Some(BedHalf {
                is_head: call_method(env, &part, &ENUM_ORDINAL, &[])?.i()? == 0,
                step: [
                    call_method(env, &facing, &MOJANG.world.direction_step_x, &[])?.i()?,
                    call_method(env, &facing, &MOJANG.world.direction_step_z, &[])?.i()?,
                ],
            }))
        })
    }

    fn bed_predicate(&self, env: &mut Env) -> Result<&Handle, SdkError> {
        const OR: Member = Member::new(
            "java.util.function.Predicate",
            "or",
            "(Ljava/util/function/Predicate;)Ljava/util/function/Predicate;",
        );

        if let Some(predicate) = self.bed_predicate.get() {
            return Ok(predicate);
        }

        let predicate = env.with_local_frame(64, |env| {
            let registry = self
                .classes
                .static_field(env, &MOJANG.world.block_registry)?
                .l()?;

            let mut combined: Option<JObject> = None;

            for block in elements(env, &registry)? {
                if !self
                    .classes
                    .is_instance(env, &block, MOJANG.world.bed_block_class)?
                {
                    continue;
                }

                let predicate = self.classes.call_static_object(
                    env,
                    &MOJANG.world.predicate_for_block,
                    &[JValue::Object(&block)],
                )?;

                combined = Some(match combined {
                    Some(previous) => {
                        call_method(env, &previous, &OR, &[JValue::Object(&predicate)])?.l()?
                    }

                    None => predicate,
                });
            }

            let combined = combined.ok_or(SdkError::UnexpectedNull { member: "BedBlock" })?;

            Ok::<_, SdkError>(env.new_global_ref(combined)?)
        })?;

        Ok(self.bed_predicate.get_or_init(|| predicate))
    }

    pub(super) fn state_id(&self, env: &mut Env, state: &JObject) -> Result<i32, SdkError> {
        Ok(self
            .classes
            .call_static(env, &MOJANG.world.block_state_id, &[JValue::Object(state)])?
            .i()?)
    }
}

fn block_kind(path: &str) -> BlockKind {
    match path {
        "glass" => BlockKind::Glass,
        "clay" => BlockKind::Clay,
        "end_stone" => BlockKind::EndStone,
        "ladder" => BlockKind::Ladder,
        "obsidian" => BlockKind::Obsidian,
        "ice" => BlockKind::Ice,
        "packed_ice" => BlockKind::PackedIce,
        "terracotta" => BlockKind::Terracotta,
        _ if path.ends_with("_glazed_terracotta") => BlockKind::Other,
        _ if path.ends_with("_terracotta") => BlockKind::Terracotta,
        _ if path.ends_with("_wool") => BlockKind::Wool,
        _ if path.ends_with("_planks") => BlockKind::Planks,
        _ if path.ends_with("_stained_glass") => BlockKind::StainedGlass,
        _ => BlockKind::Other,
    }
}
