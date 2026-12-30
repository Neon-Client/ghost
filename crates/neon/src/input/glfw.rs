use jni::{Env, JValue, objects::JObject};
use neon_jvm::{Member, Outcome, Value, call_method};
use neon_sdk::hook_member;
use neon_ui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};

use crate::{
    input::{
        InputError, Key as GameKey,
        modern::{KeyAction, classes, on_key, window, window_handle},
    },
    menu::{self, INPUT},
};

pub fn install(env: &mut Env) -> Result<(), InputError> {
    hook_member(
        env,
        &Member::new(
            "net.minecraft.client.KeyboardHandler",
            "keyPress",
            "(JILnet/minecraft/client/input/KeyEvent;)V",
        ),
        |env, invocation| {
            let [_, Value::Int(action), Value::Object(event)] = invocation.arguments() else {
                return Ok(Outcome::Proceed);
            };

            Ok(on_key_press(env, *action, event)?)
        },
    )?;

    hook_member(
        env,
        &Member::new(
            "net.minecraft.client.KeyboardHandler",
            "charTyped",
            "(JLnet/minecraft/client/input/CharacterEvent;)V",
        ),
        |env, invocation| {
            let [_, Value::Object(event)] = invocation.arguments() else {
                return Ok(Outcome::Proceed);
            };

            if !menu::is_open() {
                return Ok(Outcome::Proceed);
            }

            on_character(env, event)?;

            Ok(Outcome::Cancel)
        },
    )?;

    hook_member(
        env,
        &Member::new(
            "net.minecraft.client.KeyboardHandler",
            "preeditCallback",
            "(JLnet/minecraft/client/input/PreeditEvent;)V",
        ),
        |_env, _invocation| {
            Ok(if menu::is_open() {
                Outcome::Cancel
            } else {
                Outcome::Proceed
            })
        },
    )?;

    hook_member(
        env,
        &Member::new(
            "net.minecraft.client.MouseHandler",
            "onButton",
            "(JLnet/minecraft/client/input/MouseButtonInfo;I)V",
        ),
        |env, invocation| {
            let [_, Value::Object(info), Value::Int(action)] = invocation.arguments() else {
                return Ok(Outcome::Proceed);
            };

            if !menu::is_open() {
                return Ok(Outcome::Proceed);
            }

            let pressed = *action != 0;

            on_button(env, info, pressed)?;

            Ok(if pressed {
                Outcome::Cancel
            } else {
                Outcome::Proceed
            })
        },
    )?;

    hook_member(
        env,
        &Member::new("net.minecraft.client.MouseHandler", "onMove", "(JDD)V"),
        |env, invocation| {
            let [_, Value::Double(x), Value::Double(y)] = invocation.arguments() else {
                return Ok(Outcome::Proceed);
            };

            if !menu::is_open() {
                return Ok(Outcome::Proceed);
            }

            INPUT.push(Event::PointerMoved(to_pixels(env, *x, *y)?));

            Ok(Outcome::Cancel)
        },
    )?;

    hook_member(
        env,
        &Member::new("net.minecraft.client.MouseHandler", "onScroll", "(JDD)V"),
        |_env, invocation| {
            let [_, Value::Double(x), Value::Double(y)] = invocation.arguments() else {
                return Ok(Outcome::Proceed);
            };

            if !menu::is_open() {
                return Ok(Outcome::Proceed);
            }

            INPUT.push(Event::Scroll(vec2(*x as f32, *y as f32)));

            Ok(Outcome::Cancel)
        },
    )?;

    Ok(())
}

fn on_key_press<'local>(
    env: &mut Env,
    action: i32,
    event: &JObject,
) -> Result<Outcome<'local>, InputError> {
    let code = key_event(env, event, "key")?;
    let modifiers = key_event(env, event, "modifiers")?;
    let action = match action {
        0 => KeyAction::Release,
        1 => KeyAction::Press,
        _ => KeyAction::Repeat,
    };
    let key = editing_key(code);

    if let Some(outcome) = on_key(
        env,
        GameKey::from_glfw(code),
        key == Some(Key::Escape),
        action,
    )? {
        return Ok(outcome);
    }

    if !menu::is_open() {
        return Ok(Outcome::Proceed);
    }

    let pressed = action != KeyAction::Release;

    if let Some(key) = key {
        INPUT.push(Event::Key {
            key,
            pressed,
            modifiers: Modifiers {
                ctrl: modifiers & 2 != 0,
                shift: modifiers & 1 != 0,
            },
        });
    }

    Ok(if pressed {
        Outcome::Cancel
    } else {
        Outcome::Proceed
    })
}

fn on_character(env: &mut Env, event: &JObject) -> Result<(), InputError> {
    let codepoint = call_method(
        env,
        event,
        &Member::new(
            "net.minecraft.client.input.CharacterEvent",
            "codepoint",
            "()I",
        ),
        &[],
    )?
    .i()?;

    if let Some(character) = char::from_u32(codepoint as u32)
        && !character.is_control()
    {
        INPUT.push(Event::Text(character.into()));
    }

    Ok(())
}

fn on_button(env: &mut Env, info: &JObject, pressed: bool) -> Result<(), InputError> {
    let button = call_method(
        env,
        info,
        &Member::new(
            "net.minecraft.client.input.MouseButtonInfo",
            "button",
            "()I",
        ),
        &[],
    )?
    .i()?;
    let button = match button {
        0 => PointerButton::Primary,
        1 => PointerButton::Secondary,
        2 => PointerButton::Middle,
        3 => PointerButton::Extra1,
        4 => PointerButton::Extra2,
        _ => return Ok(()),
    };

    INPUT.push(Event::PointerButton {
        pos: cursor(env)?,
        button,
        pressed,
    });

    Ok(())
}

fn cursor(env: &mut Env) -> Result<Pos2, InputError> {
    env.with_local_frame(8, |env| {
        let handle = window_handle(env)?;
        let x = env.new_double_array(1)?;
        let y = env.new_double_array(1)?;

        classes()?.call_static(
            env,
            &Member::new("org.lwjgl.glfw.GLFW", "glfwGetCursorPos", "(J[D[D)V"),
            &[JValue::Long(handle), JValue::Object(&x), JValue::Object(&y)],
        )?;

        let mut position = [0.0; 2];

        x.get_region(env, 0, &mut position[..1])?;
        y.get_region(env, 0, &mut position[1..])?;

        to_pixels(env, position[0], position[1])
    })
}

fn to_pixels(env: &mut Env, x: f64, y: f64) -> Result<Pos2, InputError> {
    env.with_local_frame(4, |env| {
        let window = window(env)?;
        let pixels = window_width(env, &window, "getWidth")?;
        let points = window_width(env, &window, "getScreenWidth")?;

        let density = f64::from(pixels) / f64::from(points);

        Ok(pos2((x * density) as f32, (y * density) as f32))
    })
}

fn window_width(env: &mut Env, window: &JObject, name: &'static str) -> Result<i32, InputError> {
    let member = Member::new("com.mojang.blaze3d.platform.Window", name, "()I");

    Ok(call_method(env, window, &member, &[])?.i()?)
}

fn key_event(env: &mut Env, event: &JObject, name: &'static str) -> Result<i32, InputError> {
    let member = Member::new("net.minecraft.client.input.KeyEvent", name, "()I");

    Ok(call_method(env, event, &member, &[])?.i()?)
}

fn editing_key(code: i32) -> Option<Key> {
    match code {
        65 => Some(Key::A),
        67 => Some(Key::C),
        70 => Some(Key::F),
        86 => Some(Key::V),
        88 => Some(Key::X),
        256 => Some(Key::Escape),
        257 | 335 => Some(Key::Enter),
        258 => Some(Key::Tab),
        259 => Some(Key::Backspace),
        261 => Some(Key::Delete),
        262 => Some(Key::ArrowRight),
        263 => Some(Key::ArrowLeft),
        264 => Some(Key::ArrowDown),
        265 => Some(Key::ArrowUp),
        266 => Some(Key::PageUp),
        267 => Some(Key::PageDown),
        268 => Some(Key::Home),
        269 => Some(Key::End),
        _ => None,
    }
}
