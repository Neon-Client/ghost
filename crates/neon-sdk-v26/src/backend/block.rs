use jni::{
    Env, JValue,
    objects::{JIntArray, JObject},
};
use neon_jvm::{
    Member, call_bool, call_method, call_object, call_string, elements, field_object, java_string,
};
use neon_sdk::{AmbientOcclusion, BlockState, IconFrame, ItemIcon, ItemInfo, SdkError};

use super::ModernBackend;
use crate::mappings::MOJANG;

impl ModernBackend {
    pub(super) fn items(&self, env: &mut Env) -> Result<Vec<ItemInfo>, SdkError> {
        env.with_local_frame(8, |env| {
            let registry = self
                .classes
                .static_field(env, &MOJANG.world.item_registry)?
                .l()?;
            let mut items = Vec::new();

            for item in elements(env, &registry)? {
                let info = env.with_local_frame(8, |env| {
                    let key = call_method(
                        env,
                        &registry,
                        &MOJANG.world.registry_key,
                        &[JValue::Object(&item)],
                    )?
                    .l()?;
                    let id = call_string(env, &key, &MOJANG.world.identifier_to_string)?
                        .unwrap_or_default();
                    let stack = self.classes.new_object(
                        env,
                        &MOJANG.world.new_block_stack,
                        &[JValue::Object(&item)],
                    )?;
                    let name = call_object(env, &stack, &MOJANG.world.stack_hover_name)?;

                    let name = call_string(env, &name, &MOJANG.world.component_string)?
                        .unwrap_or_else(|| id.clone());
                    let places_block =
                        self.classes
                            .is_instance(env, &item, MOJANG.world.block_item_class)?;

                    Ok::<_, SdkError>(ItemInfo {
                        id,
                        name,
                        places_block,
                    })
                })?;

                items.push(info);
            }

            Ok(items)
        })
    }

    pub(super) fn item_block_states(
        &self,
        env: &mut Env,
        id: &str,
    ) -> Result<Vec<BlockState>, SdkError> {
        env.with_local_frame(16, |env| {
            let item = self.item_by_id(env, id)?;

            if item.is_null()
                || !self
                    .classes
                    .is_instance(env, &item, MOJANG.world.block_item_class)?
            {
                return Ok(Vec::new());
            }

            let block = call_object(env, &item, &MOJANG.world.block_item_block)?;
            let definition = call_object(env, &block, &MOJANG.world.block_state_definition)?;
            let possible = call_object(env, &definition, &MOJANG.world.possible_states)?;
            let mut states = Vec::new();

            for state in elements(env, &possible)? {
                states.push(BlockState(self.state_id(env, &state)?));
            }

            Ok(states)
        })
    }

    pub(super) fn item_by_id<'local>(
        &self,
        env: &mut Env<'local>,
        id: &str,
    ) -> Result<JObject<'local>, SdkError> {
        let registry = self
            .classes
            .static_field(env, &MOJANG.world.item_registry)?
            .l()?;
        let text = java_string(env, id)?;
        let identifier = self.classes.call_static_object(
            env,
            &MOJANG.world.identifier_try_parse,
            &[JValue::Object(&text)],
        )?;

        if identifier.is_null() {
            return Ok(JObject::null());
        }

        Ok(call_method(
            env,
            &registry,
            &MOJANG.world.registry_value,
            &[JValue::Object(&identifier)],
        )?
        .l()?)
    }

    pub(super) fn ambient_occlusion(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<AmbientOcclusion, SdkError> {
        const BOOLEAN_VALUE: Member = Member::new("java.lang.Boolean", "booleanValue", "()Z");

        env.with_local_frame(8, |env| {
            let options = field_object(env, minecraft, &MOJANG.client.options)?;
            let option = call_object(env, &options, &MOJANG.client.ambient_occlusion)?;
            let value = call_object(env, &option, &MOJANG.client.option_get)?;

            Ok(if call_bool(env, &value, &BOOLEAN_VALUE)? {
                AmbientOcclusion::Maximum
            } else {
                AmbientOcclusion::Off
            })
        })
    }

    pub(super) fn set_ambient_occlusion(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        mode: AmbientOcclusion,
    ) -> Result<(), SdkError> {
        const VALUE_OF: Member =
            Member::new("java.lang.Boolean", "valueOf", "(Z)Ljava/lang/Boolean;");

        env.with_local_frame(8, |env| {
            let options = field_object(env, minecraft, &MOJANG.client.options)?;
            let option = call_object(env, &options, &MOJANG.client.ambient_occlusion)?;
            let value = self.classes.call_static_object(
                env,
                &VALUE_OF,
                &[JValue::Bool(mode != AmbientOcclusion::Off)],
            )?;

            call_method(
                env,
                &option,
                &MOJANG.client.option_set,
                &[JValue::Object(&value)],
            )?;

            Ok(())
        })
    }

    pub(super) fn reload_chunks(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let extractor = field_object(env, minecraft, &MOJANG.client.level_extractor)?;

            if extractor.is_null() {
                return Ok(());
            }

            call_method(env, &extractor, &MOJANG.client.extractor_all_changed, &[])?;

            Ok(())
        })
    }
}

pub(super) fn block_icon(
    env: &mut Env,
    models: &JObject,
    item: &JObject,
) -> Result<Option<ItemIcon>, SdkError> {
    env.with_local_frame(16, |env| {
        let block = call_object(env, item, &MOJANG.world.block_item_block)?;
        let state = call_object(env, &block, &MOJANG.world.default_block_state)?;
        let material = call_method(
            env,
            models,
            &MOJANG.render.particle_material,
            &[JValue::Object(&state)],
        )?
        .l()?;

        if material.is_null() {
            return Ok(None);
        }

        let sprite = call_object(env, &material, &MOJANG.render.material_sprite)?;
        let contents = call_object(env, &sprite, &MOJANG.render.sprite_contents)?;
        let image = field_object(env, &contents, &MOJANG.render.contents_image)?;

        if image.is_null() || call_bool(env, &image, &MOJANG.render.image_closed)? {
            return Ok(None);
        }

        let width = call_method(env, &contents, &MOJANG.render.contents_width, &[])?.i()?;
        let height = call_method(env, &contents, &MOJANG.render.contents_height, &[])?.i()?;
        let sheet_width = call_method(env, &image, &MOJANG.render.image_width, &[])?.i()?;

        let pixels = call_object(env, &image, &MOJANG.render.image_pixels)?;
        let pixels = env.cast_local::<JIntArray>(pixels)?;
        let mut sheet = vec![0; pixels.len(env)?];

        pixels.get_region(env, 0, &mut sheet)?;

        let animation = field_object(env, &contents, &MOJANG.render.contents_animation)?;
        let mut sequence = Vec::new();

        if !animation.is_null() {
            let frames = field_object(env, &animation, &MOJANG.render.animation_frames)?;

            for frame in elements(env, &frames)? {
                sequence.push(IconFrame {
                    frame: call_method(env, &frame, &MOJANG.render.frame_index, &[])?.i()? as usize,
                    ticks: call_method(env, &frame, &MOJANG.render.frame_time, &[])?.i()? as u32,
                });
            }
        }

        let sheet: Vec<u32> = sheet.into_iter().map(|pixel| pixel as u32).collect();

        Ok(ItemIcon::from_sheet(
            &sheet,
            sheet_width as u32,
            width as u32,
            height as u32,
            &sequence,
        ))
    })
}
