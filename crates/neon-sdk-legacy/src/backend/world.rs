use jni::{
    Env, JValue,
    objects::{JByteArray, JCharArray, JObject, JObjectArray},
};
use neon_jvm::{
    Member, call_bool, call_method, call_object, elements, field_double, field_int, field_object,
};
use neon_sdk::{Aabb, Bed, Block, BlockKind, BlockPos, BlockState, Handle, SdkError, Vec3};

use super::LegacyBackend;
use crate::movement;

impl LegacyBackend {
    pub(super) fn level(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        self.optional_field(env, minecraft, &self.mappings.the_world)
    }

    pub(super) fn level_entities(
        &self,
        env: &mut Env,
        level: &JObject,
    ) -> Result<Vec<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let list = field_object(env, level, &self.mappings.loaded_entity_list)?;

            Ok(elements(env, &list)?)
        })
    }

    pub(super) fn level_players(
        &self,
        env: &mut Env,
        level: &JObject,
    ) -> Result<Vec<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let list = field_object(env, level, &self.mappings.player_entities)?;

            Ok(elements(env, &list)?)
        })
    }

    pub(super) fn level_collisions(
        &self,
        env: &mut Env,
        level: &JObject,
        entity: &JObject,
        area: Aabb,
    ) -> Result<Vec<Aabb>, SdkError> {
        movement::collisions(env, &self.classes, self.mappings, level, entity, area)
    }

    pub(super) fn level_friction(
        &self,
        env: &mut Env,
        level: &JObject,
        position: Vec3,
    ) -> Result<f32, SdkError> {
        movement::friction(env, &self.classes, self.mappings, level, position)
    }

    pub(super) fn level_clip_blocks(
        &self,
        env: &mut Env,
        level: &JObject,
        from: Vec3,
        to: Vec3,
    ) -> Result<Option<Vec3>, SdkError> {
        env.with_local_frame(12, |env| {
            let start = movement::create_vec(
                env,
                &self.classes,
                self.mappings,
                &[
                    JValue::Double(from.x),
                    JValue::Double(from.y),
                    JValue::Double(from.z),
                ],
            )?;
            let end = movement::create_vec(
                env,
                &self.classes,
                self.mappings,
                &[
                    JValue::Double(to.x),
                    JValue::Double(to.y),
                    JValue::Double(to.z),
                ],
            )?;

            let hit = call_method(
                env,
                level,
                &self.mappings.ray_trace_blocks,
                &[
                    JValue::Object(&start),
                    JValue::Object(&end),
                    JValue::Bool(false),
                    JValue::Bool(true),
                    JValue::Bool(false),
                ],
            )?
            .l()?;

            if hit.is_null() {
                return Ok(None);
            }

            let kind = field_object(env, &hit, &self.mappings.type_of_hit)?;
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

            let location = field_object(env, &hit, &self.mappings.hit_vec)?;

            Ok(Some(Vec3 {
                x: field_double(env, &location, &self.mappings.vec_x)?,
                y: field_double(env, &location, &self.mappings.vec_y)?,
                z: field_double(env, &location, &self.mappings.vec_z)?,
            }))
        })
    }

    pub(super) fn level_is_liquid(
        &self,
        env: &mut Env,
        level: &JObject,
        position: Vec3,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(8, |env| {
            let block = if let (Some(new_pos), Some(get_state)) =
                (&self.mappings.new_block_pos, &self.mappings.get_block_state)
            {
                let pos = self.classes.new_object(
                    env,
                    new_pos,
                    &[
                        JValue::Double(position.x),
                        JValue::Double(position.y),
                        JValue::Double(position.z),
                    ],
                )?;
                let state = call_method(env, level, get_state, &[JValue::Object(&pos)])?.l()?;

                call_object(env, &state, &self.mappings.get_block)?
            } else {
                call_method(
                    env,
                    level,
                    &self.mappings.get_block,
                    &[
                        JValue::Int(position.x.floor() as i32),
                        JValue::Int(position.y.floor() as i32),
                        JValue::Int(position.z.floor() as i32),
                    ],
                )?
                .l()?
            };
            let material = call_object(env, &block, &self.mappings.block_material)?;

            Ok(call_bool(
                env,
                &material,
                &self.mappings.material_is_liquid,
            )?)
        })
    }

    pub(super) fn level_entity(
        &self,
        env: &mut Env,
        level: &JObject,
        id: i32,
    ) -> Result<Option<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let entity = call_method(
                env,
                level,
                &self.mappings.get_entity_by_id,
                &[JValue::Int(id)],
            )?
            .l()?;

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
        env.with_local_frame(4, |env| {
            let provider = field_object(env, level, &self.mappings.client_chunk_provider)?;
            let chunks = field_object(env, &provider, &self.mappings.chunk_listing)?;

            Ok(elements(env, &chunks)?)
        })
    }

    pub(super) fn level_block_state(
        &self,
        env: &mut Env,
        level: &JObject,
        position: BlockPos,
    ) -> Result<BlockState, SdkError> {
        env.with_local_frame(4, |env| {
            if let (Some(new_pos), Some(get_state), Some(get_state_id)) = (
                &self.mappings.new_block_pos,
                &self.mappings.get_block_state,
                &self.mappings.get_state_id,
            ) {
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
                let raw = self
                    .classes
                    .call_static(env, get_state_id, &[JValue::Object(&state)])?
                    .i()?;

                return Ok(BlockState((raw & 0xFFF) << 4 | (raw >> 12 & 0xF)));
            }

            let coordinates = [
                JValue::Int(position.x),
                JValue::Int(position.y),
                JValue::Int(position.z),
            ];

            let block = call_method(env, level, &self.mappings.get_block, &coordinates)?.l()?;
            let id = self
                .classes
                .call_static(
                    env,
                    &self.mappings.get_id_from_block,
                    &[JValue::Object(&block)],
                )?
                .i()?;
            let meta = call_method(
                env,
                level,
                self.mappings.get_block_metadata.as_ref().unwrap(),
                &coordinates,
            )?
            .i()?;

            Ok(BlockState(id << 4 | (meta & 0xF)))
        })
    }

    pub(super) fn chunk_beds(&self, env: &mut Env, chunk: &JObject) -> Result<Vec<Bed>, SdkError> {
        env.with_local_frame(8, |env| {
            let storages = field_object(env, chunk, &self.mappings.storage_arrays)?;
            let storages = env.cast_local::<JObjectArray>(storages)?;

            let base_x = field_int(env, chunk, &self.mappings.chunk_x)? * 16;
            let base_z = field_int(env, chunk, &self.mappings.chunk_z)? * 16;

            let mut beds = Vec::new();

            for index in 0..storages.len(env)? {
                let storage = storages.get_element(env, index)?;

                if storage.is_null() {
                    continue;
                }

                let base = BlockPos::new(
                    base_x,
                    field_int(env, &storage, &self.mappings.storage_y_base)?,
                    base_z,
                );

                env.with_local_frame(4, |env| self.storage_beds(env, &storage, base, &mut beds))?;
                env.delete_local_ref(storage);
            }

            Ok(beds)
        })
    }

    pub(super) fn block(&self, _env: &mut Env, state: BlockState) -> Result<Block, SdkError> {
        let id = state.0 >> 4;
        let kind = match id {
            5 => BlockKind::Planks,
            20 => BlockKind::Glass,
            35 => BlockKind::Wool,
            49 => BlockKind::Obsidian,
            65 => BlockKind::Ladder,
            79 => BlockKind::Ice,
            82 => BlockKind::Clay,
            95 => BlockKind::StainedGlass,
            121 => BlockKind::EndStone,
            159 | 172 => BlockKind::Terracotta,
            174 => BlockKind::PackedIce,
            _ => BlockKind::Other,
        };

        Ok(Block {
            kind,
            name: format!("{id:03}:{:02}", item_variant(state)),
        })
    }

    pub(super) fn block_item(&self, env: &mut Env, state: BlockState) -> Result<Handle, SdkError> {
        env.with_local_frame(4, |env| {
            let block = self.classes.call_static_object(
                env,
                &self.mappings.get_block_by_id,
                &[JValue::Int(state.0 >> 4)],
            )?;
            let stack = self.classes.new_object(
                env,
                &self.mappings.new_block_stack,
                &[
                    JValue::Object(&block),
                    JValue::Int(1),
                    JValue::Int(item_variant(state)),
                ],
            )?;

            Ok(env.new_global_ref(stack)?)
        })
    }

    fn storage_beds(
        &self,
        env: &mut Env,
        storage: &JObject,
        base: BlockPos,
        beds: &mut Vec<Bed>,
    ) -> Result<(), SdkError> {
        let mut metas = [0; 4096];
        let mut halves = Vec::new();

        if let Some(storage_data) = &self.mappings.storage_data {
            let data = field_object(env, storage, storage_data)?;
            let data = env.cast_local::<JCharArray>(data)?;
            let mut states = [0; 4096];

            data.get_region(env, 0, &mut states)?;

            for (index, state) in states.into_iter().enumerate() {
                let state = i32::from(state);

                if state >> 4 == 26 {
                    metas[index] = state & 0xF;
                    halves.push(index);
                }
            }
        } else {
            let ids = field_object(
                env,
                storage,
                self.mappings.storage_block_lsb.as_ref().unwrap(),
            )?;
            let ids = env.cast_local::<JByteArray>(ids)?;
            let mut blocks = [0; 4096];

            ids.get_region(env, 0, &mut blocks)?;

            for (index, block) in blocks.into_iter().enumerate() {
                if i32::from(block as u8) == 26 {
                    let [x, y, z] = section_coordinates(index);

                    metas[index] = call_method(
                        env,
                        storage,
                        &self.mappings.storage_metadata,
                        &[JValue::Int(x), JValue::Int(y), JValue::Int(z)],
                    )?
                    .i()?;
                    halves.push(index);
                }
            }
        }

        for index in halves {
            let meta = metas[index];

            if meta & 8 == 0 {
                continue;
            }

            let [x, y, z] = section_coordinates(index);
            let [step_x, step_z] = match meta & 3 {
                0 => [0, 1],
                1 => [-1, 0],
                2 => [0, -1],
                _ => [1, 0],
            };

            let head = base.offset(x, y, z);

            beds.push(Bed {
                head,
                foot: head.offset(-step_x, 0, -step_z),
            });
        }

        Ok(())
    }
}

fn section_coordinates(index: usize) -> [i32; 3] {
    let index = index as i32;

    [index & 0xF, index >> 8, index >> 4 & 0xF]
}

fn item_variant(state: BlockState) -> i32 {
    match state.0 >> 4 {
        5 | 35 | 95 | 159 => state.0 & 0xF,
        _ => 0,
    }
}
