use jni::{Env, JValue, objects::JObject};
use neon_jvm::{GameClasses, Member, Outcome, Value, call_method};
use neon_sdk::{GameVersion, backend, hook_member};
use sdl3_sys::{
    events::{
        SDL_EVENT_KEY_DOWN, SDL_EVENT_KEY_UP, SDL_EVENT_MOUSE_BUTTON_UP, SDL_Event, SDL_EventType,
    },
    keycode::SDLK_ESCAPE,
};

use crate::{
    input::{InputError, Key, glfw, press_bound, release_bound},
    menu::{self, INPUT},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Press,
    Repeat,
    Release,
}

pub fn install(env: &mut Env) -> Result<(), InputError> {
    match backend()?.info().version {
        GameVersion::V26_2 => glfw::install(env)?,
        _ => install_sdl(env)?,
    }

    install_cursor(env)
}

fn install_sdl(env: &mut Env) -> Result<(), InputError> {
    for name in [
        "handleKeyEvent",
        "handleTextInputEvent",
        "handleTextEditingEvent",
        "handleMouseMotionEvent",
        "handleMouseButtonEvent",
        "handleMouseWheelEvent",
    ] {
        hook_member(
            env,
            &Member::new(
                "com.mojang.blaze3d.platform.SDLEventHandler",
                name,
                "(Lorg/lwjgl/sdl/SDL_Event;)V",
            ),
            |env, invocation| {
                let [Value::Object(event)] = invocation.arguments() else {
                    return Ok(Outcome::Proceed);
                };

                Ok(on_event(env, event)?)
            },
        )?;
    }

    super::drop::install_modern(env)?;

    Ok(())
}

fn install_cursor(env: &mut Env) -> Result<(), InputError> {
    hook_member(
        env,
        &Member::new("net.minecraft.client.MouseHandler", "grabMouse", "()V"),
        |_env, _invocation| {
            if menu::is_open() {
                menu::note_regrab();

                return Ok(Outcome::Cancel);
            }

            Ok(Outcome::Proceed)
        },
    )?;

    let cursor_members: [(&str, &str); 2] = match backend()?.info().version {
        GameVersion::V26_2 | GameVersion::V26_4 => [
            ("getScaledXPos", "(Lcom/mojang/blaze3d/platform/Window;)D"),
            ("getScaledYPos", "(Lcom/mojang/blaze3d/platform/Window;)D"),
        ],
        _ => [("xpos", "()D"), ("ypos", "()D")],
    };

    for (name, descriptor) in cursor_members {
        let _ = hook_member(
            env,
            &Member::new("net.minecraft.client.MouseHandler", name, descriptor),
            |_env, _invocation| {
                if menu::is_open() {
                    return Ok(Outcome::Return(Value::Double(-1.0)));
                }

                Ok(Outcome::Proceed)
            },
        );
    }

    Ok(())
}

fn on_event<'local>(env: &mut Env, event: &JObject) -> Result<Outcome<'local>, InputError> {
    let address = call_method(
        env,
        event,
        &Member::new("org.lwjgl.sdl.SDL_Event", "address", "()J"),
        &[],
    )?
    .j()?;
    let Some(event) = (unsafe { (address as usize as *const SDL_Event).as_ref() }) else {
        return Ok(Outcome::Proceed);
    };
    let kind = SDL_EventType(unsafe { event.r#type });

    if kind == SDL_EVENT_KEY_DOWN || kind == SDL_EVENT_KEY_UP {
        let code = unsafe { event.key.key };
        let action = if kind == SDL_EVENT_KEY_UP {
            KeyAction::Release
        } else if unsafe { event.key.repeat } {
            KeyAction::Repeat
        } else {
            KeyAction::Press
        };

        if let Some(outcome) = on_key(env, Key::from_sdl(code), code == SDLK_ESCAPE, action)? {
            return Ok(outcome);
        }
    }

    if !menu::is_open() {
        return Ok(Outcome::Proceed);
    }

    let density = pixel_density(env)?;

    unsafe { INPUT.observe(event, density) };

    if kind == SDL_EVENT_KEY_UP || kind == SDL_EVENT_MOUSE_BUTTON_UP {
        return Ok(Outcome::Proceed);
    }

    Ok(Outcome::Cancel)
}

pub fn on_key<'local>(
    env: &mut Env,
    key: Option<Key>,
    escape: bool,
    action: KeyAction,
) -> Result<Option<Outcome<'local>>, InputError> {
    if action == KeyAction::Release {
        if let Some(key) = key {
            release_bound(key);
        }

        return Ok(None);
    }

    if menu::is_capturing() {
        if action == KeyAction::Press {
            menu::finish_capture(key.filter(|_| !escape));
        }

        return Ok(Some(Outcome::Cancel));
    }

    if key == Some(menu::key()) {
        if !menu::is_open() && neon_sdk::Minecraft::get(env)?.is_chat_open(env)? {
            return Ok(Some(Outcome::Proceed));
        }

        if action == KeyAction::Press {
            menu::toggle(env)?;
        }

        return Ok(Some(Outcome::Cancel));
    }

    if action == KeyAction::Press
        && let Some(key) = key
    {
        press_bound(env, key)?;
    }

    if escape && menu::is_open() {
        menu::close(env)?;

        return Ok(Some(Outcome::Cancel));
    }

    Ok(None)
}

fn pixel_density(env: &mut Env) -> Result<f32, InputError> {
    env.with_local_frame(4, |env| {
        let handle = window_handle(env)?;

        Ok(classes()?
            .call_static(
                env,
                &Member::new(
                    "org.lwjgl.sdl.SDLVideo",
                    "SDL_GetWindowPixelDensity",
                    "(J)F",
                ),
                &[JValue::Long(handle)],
            )?
            .f()?)
    })
}

pub fn window<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, InputError> {
    let minecraft = classes()?.call_static_object(
        env,
        &Member::new(
            "net.minecraft.client.Minecraft",
            "getInstance",
            "()Lnet/minecraft/client/Minecraft;",
        ),
        &[],
    )?;

    Ok(call_method(
        env,
        &minecraft,
        &Member::new(
            "net.minecraft.client.Minecraft",
            "getWindow",
            "()Lcom/mojang/blaze3d/platform/Window;",
        ),
        &[],
    )?
    .l()?)
}

pub fn window_handle(env: &mut Env) -> Result<i64, InputError> {
    let window = window(env)?;

    Ok(call_method(
        env,
        &window,
        &Member::new("com.mojang.blaze3d.platform.Window", "handle", "()J"),
        &[],
    )?
    .j()?)
}

pub fn classes() -> Result<parking_lot::MappedRwLockReadGuard<'static, GameClasses>, InputError> {
    Ok(parking_lot::MappedRwLockReadGuard::map(
        backend()?,
        |backend| backend.classes(),
    ))
}
