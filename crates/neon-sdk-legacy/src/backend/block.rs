use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    Member, call_method, call_string, elements, field_int, field_object, set_field_int,
};
use neon_sdk::{AmbientOcclusion, BlockState, ItemInfo, SdkError};

use super::LegacyBackend;

impl LegacyBackend {
    pub(super) fn items(&self, env: &mut Env) -> Result<Vec<ItemInfo>, SdkError> {
        env.with_local_frame(16, |env| {
            let registry = self
                .classes
                .static_field(env, &self.mappings.item_registry)?
                .l()?;
            let mut items = Vec::new();

            for item in elements(env, &registry)? {
                let info = env.with_local_frame(16, |env| {
                    let id = self.registry_id(env, &registry, &item)?;
                    let stack = self.classes.new_object(
                        env,
                        &self.mappings.new_item_stack,
                        &[JValue::Object(&item)],
                    )?;

                    let name = call_string(env, &stack, &self.mappings.stack_display_name)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| id.clone());
                    let block = self.classes.call_static_object(
                        env,
                        &self.mappings.block_from_item,
                        &[JValue::Object(&item)],
                    )?;
                    let places_block = !block.is_null()
                        && self
                            .classes
                            .call_static(
                                env,
                                &self.mappings.get_id_from_block,
                                &[JValue::Object(&block)],
                            )?
                            .i()?
                            != 0;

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
            let registry = self
                .classes
                .static_field(env, &self.mappings.item_registry)?
                .l()?;

            for item in elements(env, &registry)? {
                if self.registry_id(env, &registry, &item)? != id {
                    continue;
                }

                let block = self.classes.call_static_object(
                    env,
                    &self.mappings.block_from_item,
                    &[JValue::Object(&item)],
                )?;

                if block.is_null() {
                    return Ok(Vec::new());
                }

                let block_id = self
                    .classes
                    .call_static(
                        env,
                        &self.mappings.get_id_from_block,
                        &[JValue::Object(&block)],
                    )?
                    .i()?;

                if block_id == 0 {
                    return Ok(Vec::new());
                }

                return Ok((0..16)
                    .map(|meta| BlockState(block_id << 4 | meta))
                    .collect());
            }

            Ok(Vec::new())
        })
    }

    pub(super) fn ambient_occlusion(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<AmbientOcclusion, SdkError> {
        env.with_local_frame(4, |env| {
            let settings = field_object(env, minecraft, &self.mappings.game_settings)?;

            Ok(
                match field_int(env, &settings, &self.mappings.ambient_occlusion)? {
                    0 => AmbientOcclusion::Off,
                    1 => AmbientOcclusion::Minimum,
                    _ => AmbientOcclusion::Maximum,
                },
            )
        })
    }

    pub(super) fn set_ambient_occlusion(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        mode: AmbientOcclusion,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let settings = field_object(env, minecraft, &self.mappings.game_settings)?;

            set_field_int(
                env,
                &settings,
                &self.mappings.ambient_occlusion,
                match mode {
                    AmbientOcclusion::Off => 0,
                    AmbientOcclusion::Minimum => 1,
                    AmbientOcclusion::Maximum => 2,
                },
            )?;

            Ok(())
        })
    }

    pub(super) fn reload_chunks(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let render_global = field_object(env, minecraft, &self.mappings.render_global)?;

            if render_global.is_null() {
                return Ok(());
            }

            call_method(env, &render_global, &self.mappings.load_renderers, &[])?;

            Ok(())
        })
    }

    pub(super) fn registry_id(
        &self,
        env: &mut Env,
        registry: &JObject,
        item: &JObject,
    ) -> Result<String, SdkError> {
        const TO_STRING: Member =
            Member::new("java.lang.Object", "toString", "()Ljava/lang/String;");

        env.with_local_frame(4, |env| {
            let key = call_method(
                env,
                registry,
                &self.mappings.registry_name,
                &[JValue::Object(item)],
            )?
            .l()?;

            if key.is_null() {
                return Ok(String::new());
            }

            Ok(call_string(env, &key, &TO_STRING)?.unwrap_or_default())
        })
    }
}
