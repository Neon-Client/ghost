use std::mem;

use jni::{Env, JValue, objects::JObject};
use neon_jvm::{Member, call_double, call_method, call_object, call_void, field_object};
use neon_sdk::{GameVersion, MouseButton, Perspective, SdkError};
use sdl3_sys::{
    events::{
        SDL_EVENT_KEY_DOWN, SDL_EVENT_KEY_UP, SDL_EVENT_MOUSE_BUTTON_DOWN,
        SDL_EVENT_MOUSE_BUTTON_UP, SDL_Event, SDL_KeyboardEvent, SDL_MouseButtonEvent,
    },
    keycode::SDL_Keycode,
    mouse::{SDL_BUTTON_LEFT, SDL_BUTTON_LMASK, SDL_BUTTON_RIGHT, SDL_BUTTON_RMASK},
    scancode::SDL_Scancode,
    video::SDL_WindowID,
};

use super::ModernBackend;
use crate::{keyboard, mappings::MOJANG};

const GLFW_PRESS: i32 = 1;

impl ModernBackend {
    pub(super) fn is_button_held(
        &self,
        env: &mut Env,
        button: MouseButton,
    ) -> Result<bool, SdkError> {
        if self.version == GameVersion::V26_2 {
            return env.with_local_frame(4, |env| {
                let minecraft = self.minecraft_local(env)?;
                let handle = window_handle(env, &minecraft)?;
                let state = self
                    .classes
                    .call_static(
                        env,
                        &MOJANG.client.glfw_get_mouse_button,
                        &[JValue::Long(handle), JValue::Int(glfw_button(button))],
                    )?
                    .i()?;

                Ok(state == GLFW_PRESS)
            });
        }

        let mask = match button {
            MouseButton::Left => SDL_BUTTON_LMASK,
            MouseButton::Right => SDL_BUTTON_RMASK,
        };

        let state = self
            .classes
            .call_static(
                env,
                &MOJANG.client.get_mouse_state,
                &[JValue::Long(0), JValue::Long(0)],
            )?
            .i()?;

        Ok(state as u32 & mask.0 != 0)
    }

    pub(super) fn press(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        button: MouseButton,
        down: bool,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let handle = window_handle(env, minecraft)?;

            if self.version == GameVersion::V26_2 {
                let handler = field_object(env, minecraft, &MOJANG.client.mouse_handler)?;
                let info = self.classes.new_object(
                    env,
                    &MOJANG.client.new_mouse_button_info,
                    &[JValue::Int(glfw_button(button)), JValue::Int(0)],
                )?;

                call_method(
                    env,
                    &handler,
                    &MOJANG.client.on_mouse_button,
                    &[
                        JValue::Long(handle),
                        JValue::Object(&info),
                        JValue::Int(glfw_action(down)),
                    ],
                )?;

                return Ok(());
            }

            let window_id = self
                .classes
                .call_static(env, &MOJANG.client.get_window_id, &[JValue::Long(handle)])?
                .i()?;

            let mut event: SDL_Event = unsafe { mem::zeroed() };

            event.button = SDL_MouseButtonEvent {
                r#type: if down {
                    SDL_EVENT_MOUSE_BUTTON_DOWN
                } else {
                    SDL_EVENT_MOUSE_BUTTON_UP
                },
                windowID: SDL_WindowID(window_id as u32),
                button: match button {
                    MouseButton::Left => SDL_BUTTON_LEFT,
                    MouseButton::Right => SDL_BUTTON_RIGHT,
                } as u8,
                down,
                clicks: 1,
                ..Default::default()
            };

            self.classes.call_static(
                env,
                &MOJANG.client.push_event,
                &[JValue::Long(&raw const event as i64)],
            )?;

            Ok(())
        })
    }

    pub(super) fn click(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        button: MouseButton,
    ) -> Result<(), SdkError> {
        let method = match button {
            MouseButton::Left => &MOJANG.client.start_attack,
            MouseButton::Right => &MOJANG.client.start_use_item,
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
            let options = field_object(env, minecraft, &MOJANG.client.options)?;
            let key = field_object(env, &options, &MOJANG.client.key_sprint)?;

            call_method(
                env,
                &key,
                &MOJANG.client.set_key_down,
                &[JValue::Bool(down)],
            )?;

            Ok(())
        })
    }

    pub(super) fn press_jump_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        self.press_mapping(env, minecraft, &MOJANG.client.key_jump, down)
    }

    pub(super) fn is_jump_key_held(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        self.is_mapping_held(env, minecraft, &MOJANG.client.key_jump)
    }

    pub(super) fn set_sneak_key(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        down: bool,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let options = field_object(env, minecraft, &MOJANG.client.options)?;
            let key = field_object(env, &options, &MOJANG.client.key_shift)?;

            call_method(
                env,
                &key,
                &MOJANG.client.set_key_down,
                &[JValue::Bool(down)],
            )?;

            Ok(())
        })
    }

    pub(super) fn is_sneak_key_held(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        self.is_mapping_held(env, minecraft, &MOJANG.client.key_shift)
    }

    fn press_mapping(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        binding: &Member,
        down: bool,
    ) -> Result<(), SdkError> {
        env.with_local_frame(8, |env| {
            let options = field_object(env, minecraft, &MOJANG.client.options)?;
            let mapping = field_object(env, &options, binding)?;
            let key = field_object(env, &mapping, &MOJANG.client.key_mapping_key)?;
            let kind = call_object(env, &key, &MOJANG.client.key_type)?;
            let keyboard = keyboard::key_type(env, &self.classes, self.version)?;
            let code = call_method(env, &key, &MOJANG.client.key_value, &[])?.i()?;

            if code < 0 || !env.is_same_object(&kind, &keyboard)? {
                return Ok(());
            }

            let handle = window_handle(env, minecraft)?;

            if self.version == GameVersion::V26_2 {
                let handler = field_object(env, minecraft, &MOJANG.client.keyboard_handler)?;
                let event = self.classes.new_object(
                    env,
                    &MOJANG.client.new_key_event,
                    &[JValue::Int(code), JValue::Int(0), JValue::Int(0)],
                )?;

                call_method(
                    env,
                    &handler,
                    &MOJANG.client.on_key_press,
                    &[
                        JValue::Long(handle),
                        JValue::Int(glfw_action(down)),
                        JValue::Object(&event),
                    ],
                )?;

                return Ok(());
            }

            let keycode = self
                .classes
                .call_static(
                    env,
                    &MOJANG.client.key_from_scancode,
                    &[JValue::Int(code), JValue::Short(0), JValue::Bool(true)],
                )?
                .i()?;
            let window_id = self
                .classes
                .call_static(env, &MOJANG.client.get_window_id, &[JValue::Long(handle)])?
                .i()?;

            let mut event: SDL_Event = unsafe { mem::zeroed() };

            event.key = SDL_KeyboardEvent {
                r#type: if down {
                    SDL_EVENT_KEY_DOWN
                } else {
                    SDL_EVENT_KEY_UP
                },
                windowID: SDL_WindowID(window_id as u32),
                scancode: SDL_Scancode(code),
                key: SDL_Keycode(keycode as u32),
                down,
                ..Default::default()
            };

            self.classes.call_static(
                env,
                &MOJANG.client.push_event,
                &[JValue::Long(&raw const event as i64)],
            )?;

            Ok(())
        })
    }

    fn is_mapping_held(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        binding: &Member,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(8, |env| {
            let options = field_object(env, minecraft, &MOJANG.client.options)?;
            let mapping = field_object(env, &options, binding)?;
            let key = field_object(env, &mapping, &MOJANG.client.key_mapping_key)?;
            let kind = call_object(env, &key, &MOJANG.client.key_type)?;
            let keyboard = keyboard::key_type(env, &self.classes, self.version)?;
            let code = call_method(env, &key, &MOJANG.client.key_value, &[])?.i()?;

            if code < 0 || !env.is_same_object(&kind, &keyboard)? {
                return Ok(false);
            }

            Ok(keyboard::is_down(
                env,
                &self.classes,
                self.version,
                minecraft,
                code,
            )?)
        })
    }

    pub(super) fn perspective(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Perspective, SdkError> {
        env.with_local_frame(8, |env| {
            let options = field_object(env, minecraft, &MOJANG.client.options)?;
            let current = call_object(env, &options, &MOJANG.client.get_camera_type)?;
            let back = self
                .classes
                .static_field(env, &MOJANG.client.third_person_back)?
                .l()?;
            let front = self
                .classes
                .static_field(env, &MOJANG.client.third_person_front)?
                .l()?;

            Ok(if env.is_same_object(&current, &back)? {
                Perspective::ThirdPersonBack
            } else if env.is_same_object(&current, &front)? {
                Perspective::ThirdPersonFront
            } else {
                Perspective::FirstPerson
            })
        })
    }

    pub(super) fn set_perspective(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        perspective: Perspective,
    ) -> Result<(), SdkError> {
        env.with_local_frame(8, |env| {
            let options = field_object(env, minecraft, &MOJANG.client.options)?;
            let member = match perspective {
                Perspective::FirstPerson => &MOJANG.client.first_person,
                Perspective::ThirdPersonBack => &MOJANG.client.third_person_back,
                Perspective::ThirdPersonFront => &MOJANG.client.third_person_front,
            };
            let value = self.classes.static_field(env, member)?.l()?;

            Ok(call_void(
                env,
                &options,
                &MOJANG.client.set_camera_type,
                &value,
            )?)
        })
    }

    pub(super) fn mouse_sensitivity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<f32, SdkError> {
        env.with_local_frame(8, |env| {
            let options = field_object(env, minecraft, &MOJANG.client.options)?;
            let option = call_object(env, &options, &MOJANG.client.sensitivity)?;
            let value = call_object(env, &option, &MOJANG.client.option_get)?;

            Ok(call_double(env, &value, &MOJANG.client.number_double_value)? as f32)
        })
    }
}

fn window_handle(env: &mut Env, minecraft: &JObject) -> Result<i64, SdkError> {
    let window = call_object(env, minecraft, &MOJANG.client.get_window)?;

    Ok(call_method(env, &window, &MOJANG.client.window_handle, &[])?.j()?)
}

fn glfw_button(button: MouseButton) -> i32 {
    match button {
        MouseButton::Left => 0,
        MouseButton::Right => 1,
    }
}

fn glfw_action(down: bool) -> i32 {
    if down { GLFW_PRESS } else { 0 }
}
