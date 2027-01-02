use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

use jni::{
    Env, JValue,
    objects::{JBooleanArray, JObject},
};
use neon_jvm::{GameClasses, JvmError, Member, Outcome, Value, call_method, field_object};
use neon_sdk::{MouseButton, SdkError, backend};

use super::button_index;

static HAS_SYNTHETIC_CLICKS: AtomicBool = AtomicBool::new(false);

pub(super) fn is_active(env: &mut Env, classes: &GameClasses) -> Result<bool, JvmError> {
    classes.exists(env, "pl.tomgirl.pylon.window.MouseSdl")
}

pub(super) fn install(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    if !is_active(env, classes)? {
        return Ok(());
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &Member::new(
            "org.lwjgl.sdl.SDLMouse",
            "SDL_GetMouseState",
            "(Ljava/nio/FloatBuffer;Ljava/nio/FloatBuffer;)I",
        ),
        || HAS_SYNTHETIC_CLICKS.load(Ordering::Relaxed),
        |env, invocation| {
            let Value::Int(physical) = invocation.call_original(env)? else {
                return Ok(Outcome::Proceed);
            };

            let backend = backend()?;
            let states = env.with_local_frame(4, |env| -> Result<_, SdkError> {
                let mouse = mouse(env, backend.classes())?;
                let mut states = [false; 2];

                button_states(env, &mouse)?.get_region(env, 0, &mut states)?;

                Ok(states)
            })?;
            let reported = [MouseButton::Left, MouseButton::Right]
                .into_iter()
                .zip(states)
                .fold(physical, |mask, (button, down)| {
                    if down {
                        mask | button_mask(button)
                    } else {
                        mask & !button_mask(button)
                    }
                });

            Ok(Outcome::Return(Value::Int(reported)))
        },
    )?;

    Ok(())
}

pub(super) fn is_held(
    env: &mut Env,
    classes: &GameClasses,
    button: MouseButton,
) -> Result<bool, SdkError> {
    let physical = classes
        .call_static(
            env,
            &Member::new("org.lwjgl.sdl.SDLMouse", "nSDL_GetMouseState", "(JJ)I"),
            &[JValue::Long(0), JValue::Long(0)],
        )?
        .i()?;

    Ok(physical & button_mask(button) != 0)
}

pub(super) fn press(
    env: &mut Env,
    classes: &GameClasses,
    button: MouseButton,
    down: bool,
) -> Result<(), SdkError> {
    const PUT_EVENT: Member = Member::new(
        "pl.tomgirl.pylon.window.MouseSdl",
        "putMouseEvent",
        "(BZJ)V",
    );
    const PUT_EVENT_WITH_WHEEL: Member = Member::new(
        "pl.tomgirl.pylon.window.MouseSdl",
        "putMouseEvent",
        "(BZIJ)V",
    );

    static TAKES_WHEEL: OnceLock<bool> = OnceLock::new();

    HAS_SYNTHETIC_CLICKS.store(true, Ordering::Relaxed);

    env.with_local_frame(4, |env| {
        let mouse = mouse(env, classes)?;
        let timestamp = timestamp(env, classes)?;

        let index = JValue::Byte(button_index(button) as i8);
        let plain = [index, JValue::Bool(down), JValue::Long(timestamp)];
        let with_wheel = [
            index,
            JValue::Bool(down),
            JValue::Int(0),
            JValue::Long(timestamp),
        ];

        match TAKES_WHEEL.get() {
            Some(true) => {
                call_method(env, &mouse, &PUT_EVENT_WITH_WHEEL, &with_wheel)?;
            }

            Some(false) => {
                call_method(env, &mouse, &PUT_EVENT, &plain)?;
            }

            None => match call_method(env, &mouse, &PUT_EVENT, &plain) {
                Ok(_) => {
                    let _ = TAKES_WHEEL.set(false);
                }

                Err(JvmError::MethodNotFound { .. }) => {
                    call_method(env, &mouse, &PUT_EVENT_WITH_WHEEL, &with_wheel)?;

                    let _ = TAKES_WHEEL.set(true);
                }

                Err(error) => return Err(error.into()),
            },
        }

        button_states(env, &mouse)?.set_region(env, button_index(button), &[down])?;

        Ok(())
    })
}

pub(super) fn press_key(
    env: &mut Env,
    classes: &GameClasses,
    key: i32,
    down: bool,
) -> Result<(), SdkError> {
    const INSTANCE: Member = Member::new(
        "pl.tomgirl.pylon.window.KeyboardSdl",
        "instance",
        "()Lpl/tomgirl/pylon/window/KeyboardSdl;",
    );
    const PUT_EVENT: Member = Member::new(
        "pl.tomgirl.pylon.window.KeyboardSdl",
        "putKeyboardEvent",
        "(IBIJZ)V",
    );

    env.with_local_frame(4, |env| {
        let keyboard = classes.call_static_object(env, &INSTANCE, &[])?;
        let timestamp = timestamp(env, classes)?;

        call_method(
            env,
            &keyboard,
            &PUT_EVENT,
            &[
                JValue::Int(key),
                JValue::Byte(i8::from(down)),
                JValue::Int(0),
                JValue::Long(timestamp),
                JValue::Bool(false),
            ],
        )?;

        Ok(())
    })
}

fn mouse<'local>(
    env: &mut Env<'local>,
    classes: &GameClasses,
) -> Result<JObject<'local>, JvmError> {
    classes.call_static_object(
        env,
        &Member::new(
            "pl.tomgirl.pylon.window.MouseSdl",
            "instance",
            "()Lpl/tomgirl/pylon/window/MouseSdl;",
        ),
        &[],
    )
}

fn button_states<'local>(
    env: &mut Env<'local>,
    mouse: &JObject,
) -> Result<JBooleanArray<'local>, JvmError> {
    let states = field_object(
        env,
        mouse,
        &Member::new("pl.tomgirl.pylon.window.MouseSdl", "buttonStates", "[Z"),
    )?;

    Ok(env.cast_local::<JBooleanArray>(states)?)
}

fn button_mask(button: MouseButton) -> i32 {
    match button {
        MouseButton::Left => 1 << 0,
        MouseButton::Right => 1 << 2,
    }
}

fn timestamp(env: &mut Env, classes: &GameClasses) -> Result<i64, SdkError> {
    let ticks = classes.call_static(
        env,
        &Member::new("org.lwjgl.sdl.SDLTimer", "SDL_GetTicksNS", "()J"),
        &[],
    )?;

    Ok(ticks.j()?)
}
