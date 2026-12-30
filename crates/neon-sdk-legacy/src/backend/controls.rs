use jni::{Env, objects::JObject};
use neon_jvm::{
    Member, call_method, field_float, field_int, field_object, set_field_bool, set_field_int,
};
use neon_sdk::{MouseButton, Perspective, SdkError};

use super::LegacyBackend;
use crate::input;

impl LegacyBackend {
    pub(super) fn is_shift_held(&self, env: &mut Env) -> Result<bool, SdkError> {
        const KEY_LSHIFT: i32 = 42;
        const KEY_RSHIFT: i32 = 54;

        Ok(input::is_key_held(env, &self.classes, KEY_LSHIFT)?
            || input::is_key_held(env, &self.classes, KEY_RSHIFT)?)
    }

    pub(super) fn is_button_held(
        &self,
        env: &mut Env,
        button: MouseButton,
    ) -> Result<bool, SdkError> {
        input::is_held(env, &self.classes, button)
    }

    pub(super) fn press(
        &self,
        env: &mut Env,
        _minecraft: &JObject,
        button: MouseButton,
        down: bool,
    ) -> Result<(), SdkError> {
        input::press(env, &self.classes, button, down)
    }

    pub(super) fn click(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        button: MouseButton,
    ) -> Result<(), SdkError> {
        let method = match button {
            MouseButton::Left => &self.mappings.click_mouse,
            MouseButton::Right => &self.mappings.right_click_mouse,
        };

        call_method(env, minecraft, method, &[])?;

        Ok(())
    }

    pub(super) fn set_sprint_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let settings = field_object(env, minecraft, &self.mappings.game_settings)?;
            let key = field_object(env, &settings, &self.mappings.key_bind_sprint)?;

            Ok(set_field_bool(env, &key, &self.mappings.key_pressed, down)?)
        })
    }

    pub(super) fn press_jump_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        match self.key_code(env, minecraft, &self.mappings.key_bind_jump)? {
            Some(key) => input::press_key(env, &self.classes, key, down),
            None => Ok(()),
        }
    }

    pub(super) fn is_jump_key_held(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        match self.key_code(env, minecraft, &self.mappings.key_bind_jump)? {
            Some(key) => input::is_key_held(env, &self.classes, key),
            None => Ok(false),
        }
    }

    pub(super) fn set_sneak_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let settings = field_object(env, minecraft, &self.mappings.game_settings)?;
            let key = field_object(env, &settings, &self.mappings.key_bind_sneak)?;

            Ok(set_field_bool(env, &key, &self.mappings.key_pressed, down)?)
        })
    }

    pub(super) fn is_sneak_key_held(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        match self.key_code(env, minecraft, &self.mappings.key_bind_sneak)? {
            Some(key) => input::is_key_held(env, &self.classes, key),
            None => Ok(false),
        }
    }

    fn key_code(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        binding: &Member,
    ) -> Result<Option<i32>, SdkError> {
        env.with_local_frame(4, |env| {
            let settings = field_object(env, minecraft, &self.mappings.game_settings)?;
            let key = field_object(env, &settings, binding)?;
            let code = field_int(env, &key, &self.mappings.key_code)?;

            Ok((code > 0).then_some(code))
        })
    }

    pub(super) fn perspective(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Perspective, SdkError> {
        env.with_local_frame(4, |env| {
            let settings = field_object(env, minecraft, &self.mappings.game_settings)?;

            Ok(
                match field_int(env, &settings, &self.mappings.third_person_view)? {
                    0 => Perspective::FirstPerson,
                    1 => Perspective::ThirdPersonBack,
                    _ => Perspective::ThirdPersonFront,
                },
            )
        })
    }

    pub(super) fn set_perspective(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        perspective: Perspective,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let settings = field_object(env, minecraft, &self.mappings.game_settings)?;
            let value = match perspective {
                Perspective::FirstPerson => 0,
                Perspective::ThirdPersonBack => 1,
                Perspective::ThirdPersonFront => 2,
            };

            Ok(set_field_int(
                env,
                &settings,
                &self.mappings.third_person_view,
                value,
            )?)
        })
    }

    pub(super) fn mouse_sensitivity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<f32, SdkError> {
        env.with_local_frame(4, |env| {
            let settings = field_object(env, minecraft, &self.mappings.game_settings)?;

            Ok(field_float(
                env,
                &settings,
                &self.mappings.mouse_sensitivity,
            )?)
        })
    }
}
