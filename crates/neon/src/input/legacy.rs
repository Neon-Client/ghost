use std::sync::atomic::{AtomicBool, Ordering};

use jni::{Env, JValue, JValueOwned};
use neon_jvm::{GameClasses, Member, Outcome, Value};
use neon_sdk::{backend, hook_member};
use neon_ui::{Event, Key, Modifiers, PointerButton, pos2, vec2};
use parking_lot::Mutex;

use crate::{
    feature,
    input::{InputError, Key as GameKey, press_bound, pylon, release_bound},
    menu::{self, INPUT},
};

static POLLING: AtomicBool = AtomicBool::new(false);

struct PollGuard;

impl Drop for PollGuard {
    fn drop(&mut self) {
        POLLING.store(false, Ordering::SeqCst);
    }
}

pub fn install(env: &mut Env) -> Result<(), InputError> {
    for name in ["getX", "getY"] {
        hook_member(
            env,
            &Member::new("org.lwjgl.input.Mouse", name, "()I"),
            |_env, _invocation| {
                if menu::is_open() && !POLLING.load(Ordering::SeqCst) {
                    return Ok(Outcome::Return(Value::Int(-1)));
                }

                Ok(Outcome::Proceed)
            },
        )?;
    }

    for name in ["getDX", "getDY"] {
        hook_member(
            env,
            &Member::new("org.lwjgl.input.Mouse", name, "()I"),
            |_env, _invocation| {
                if menu::is_open() && !POLLING.load(Ordering::SeqCst) {
                    return Ok(Outcome::Return(Value::Int(0)));
                }

                Ok(Outcome::Proceed)
            },
        )?;
    }

    hook_member(
        env,
        &Member::new("org.lwjgl.input.Mouse", "isButtonDown", "(I)Z"),
        |_env, _invocation| {
            if menu::is_open() && !POLLING.load(Ordering::SeqCst) {
                return Ok(Outcome::Return(Value::Boolean(false)));
            }

            Ok(Outcome::Proceed)
        },
    )?;

    super::drop::install_legacy(env)?;

    pylon::install(env)
}

pub fn poll(env: &mut Env) -> Result<(), InputError> {
    static TOGGLE_HELD: AtomicBool = AtomicBool::new(false);
    static BINDS_HELD: Mutex<Vec<GameKey>> = Mutex::new(Vec::new());

    super::drop::poll_legacy(env)?;

    let held = is_down(env, menu::key())?;

    let was_held = TOGGLE_HELD.swap(held, Ordering::SeqCst);

    if held
        && !was_held
        && !menu::is_capturing()
        && (menu::is_open() || !neon_sdk::Minecraft::get(env)?.is_chat_open(env)?)
    {
        menu::toggle(env)?;
    }

    let mut pressed = Vec::new();

    for key in feature::bound_keys() {
        if is_down(env, key)? {
            pressed.push(key);
        }
    }

    let previous = BINDS_HELD.lock().clone();

    for key in pressed.iter().filter(|key| !previous.contains(key)) {
        press_bound(env, *key)?;
    }

    for key in previous.iter().filter(|key| !pressed.contains(key)) {
        release_bound(*key);
    }

    *BINDS_HELD.lock() = pressed;

    if !menu::is_open() {
        return Ok(());
    }

    pylon::keep_text_input(env)?;

    POLLING.store(true, Ordering::SeqCst);

    let _guard = PollGuard;

    let height = display_height(env)?;
    let x = mouse(env, "getX")?;
    let y = mouse(env, "getY")?;

    INPUT.push(Event::PointerMoved(pos2(x as f32, (height - y) as f32)));

    while next(env, "org.lwjgl.input.Mouse")? {
        let wheel = mouse(env, "getEventDWheel")?;

        if wheel != 0 {
            INPUT.push(Event::Scroll(vec2(0.0, wheel.signum() as f32)));
        }

        let button = match mouse(env, "getEventButton")? {
            0 => PointerButton::Primary,
            1 => PointerButton::Secondary,
            2 => PointerButton::Middle,
            _ => continue,
        };
        let x = mouse(env, "getEventX")?;
        let y = mouse(env, "getEventY")?;
        let pressed = classes()?
            .call_static(
                env,
                &Member::new("org.lwjgl.input.Mouse", "getEventButtonState", "()Z"),
                &[],
            )?
            .z()?;

        INPUT.push(Event::PointerButton {
            pos: pos2(x as f32, (height - y) as f32),
            button,
            pressed,
        });
    }

    while next(env, "org.lwjgl.input.Keyboard")? {
        keyboard_event(env)?;
    }

    Ok(())
}

fn is_down(env: &mut Env, key: GameKey) -> Result<bool, InputError> {
    Ok(classes()?
        .call_static(
            env,
            &Member::new("org.lwjgl.input.Keyboard", "isKeyDown", "(I)Z"),
            &[JValue::Int(key.lwjgl())],
        )?
        .z()?)
}

fn keyboard_event(env: &mut Env) -> Result<(), InputError> {
    let key = keyboard(env, "getEventKey", "()I")?.i()?;
    let pressed = keyboard(env, "getEventKeyState", "()Z")?.z()?;
    let character = keyboard(env, "getEventCharacter", "()C")?.c()?;

    const KEY_ESCAPE: i32 = 1;

    if menu::is_capturing() {
        if pressed {
            menu::finish_capture(GameKey::from_lwjgl(key).filter(|_| key != KEY_ESCAPE));
        }

        return Ok(());
    }

    if key == KEY_ESCAPE && pressed {
        return menu::close(env);
    }

    if let Some(key) = editing_key(key) {
        let ctrl = is_lwjgl_down(env, 29)? || is_lwjgl_down(env, 157)?;
        let shift = is_lwjgl_down(env, 42)? || is_lwjgl_down(env, 54)?;

        INPUT.push(Event::Key {
            key,
            pressed,
            modifiers: Modifiers { ctrl, shift },
        });
    }

    if pressed
        && let Some(character) = char::from_u32(character.into())
        && !character.is_control()
    {
        INPUT.push(Event::Text(character.into()));
    }

    Ok(())
}

fn keyboard<'local>(
    env: &mut Env<'local>,
    name: &'static str,
    descriptor: &'static str,
) -> Result<JValueOwned<'local>, InputError> {
    let member = Member::new("org.lwjgl.input.Keyboard", name, descriptor);

    Ok(classes()?.call_static(env, &member, &[])?)
}

fn is_lwjgl_down(env: &mut Env, code: i32) -> Result<bool, InputError> {
    Ok(classes()?
        .call_static(
            env,
            &Member::new("org.lwjgl.input.Keyboard", "isKeyDown", "(I)Z"),
            &[JValue::Int(code)],
        )?
        .z()?)
}

fn editing_key(code: i32) -> Option<Key> {
    match code {
        1 => Some(Key::Escape),
        14 => Some(Key::Backspace),
        28 => Some(Key::Enter),
        30 => Some(Key::A),
        33 => Some(Key::F),
        45 => Some(Key::X),
        46 => Some(Key::C),
        47 => Some(Key::V),
        199 => Some(Key::Home),
        203 => Some(Key::ArrowLeft),
        205 => Some(Key::ArrowRight),
        207 => Some(Key::End),
        211 => Some(Key::Delete),
        _ => None,
    }
}

fn mouse(env: &mut Env, name: &'static str) -> Result<i32, InputError> {
    let member = Member::new("org.lwjgl.input.Mouse", name, "()I");

    Ok(classes()?.call_static(env, &member, &[])?.i()?)
}

fn next(env: &mut Env, device: &'static str) -> Result<bool, InputError> {
    let member = Member::new(device, "next", "()Z");

    Ok(classes()?.call_static(env, &member, &[])?.z()?)
}

fn display_height(env: &mut Env) -> Result<i32, InputError> {
    let member = Member::new("org.lwjgl.opengl.Display", "getHeight", "()I");

    Ok(classes()?.call_static(env, &member, &[])?.i()?)
}

pub fn classes() -> Result<parking_lot::MappedRwLockReadGuard<'static, GameClasses>, InputError> {
    Ok(parking_lot::MappedRwLockReadGuard::map(
        backend()?,
        |backend| backend.classes(),
    ))
}
