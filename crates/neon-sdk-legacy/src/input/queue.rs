use jni::{Env, JValue};
use neon_jvm::{GameClasses, Member, call_method};
use neon_sdk::{MouseButton, SdkError};

use super::button_index;

const MOUSE_EVENT_SIZE: i32 = 22;
const KEY_EVENT_SIZE: i32 = 18;

pub(crate) fn is_held(
    env: &mut Env,
    classes: &GameClasses,
    button: MouseButton,
) -> Result<bool, SdkError> {
    let held = classes.call_static(
        env,
        &Member::new("org.lwjgl.input.Mouse", "isButtonDown", "(I)Z"),
        &[JValue::Int(button_index(button))],
    )?;

    Ok(held.z()?)
}

pub(crate) fn press(
    env: &mut Env,
    classes: &GameClasses,
    button: MouseButton,
    down: bool,
) -> Result<(), SdkError> {
    env.with_local_frame(16, |env| {
        let queue = classes
            .static_field(
                env,
                &Member::new(
                    "org.lwjgl.input.Mouse",
                    "readBuffer",
                    "Ljava/nio/ByteBuffer;",
                ),
            )?
            .l()?;

        if queue.is_null() {
            return Err(SdkError::UnexpectedNull {
                member: "Mouse.readBuffer",
            });
        }

        let nanos = classes
            .call_static(
                env,
                &Member::new("java.lang.System", "nanoTime", "()J"),
                &[],
            )?
            .j()?;

        let put_byte = Member::new("java.nio.ByteBuffer", "put", "(B)Ljava/nio/ByteBuffer;");
        let put_int = Member::new("java.nio.ByteBuffer", "putInt", "(I)Ljava/nio/ByteBuffer;");

        let flip = Member::new("java.nio.Buffer", "flip", "()Ljava/nio/Buffer;");

        call_method(
            env,
            &queue,
            &Member::new("java.nio.ByteBuffer", "compact", "()Ljava/nio/ByteBuffer;"),
            &[],
        )?;

        let remaining = call_method(
            env,
            &queue,
            &Member::new("java.nio.Buffer", "remaining", "()I"),
            &[],
        )?
        .i()?;

        if remaining < MOUSE_EVENT_SIZE {
            call_method(env, &queue, &flip, &[])?;

            return Ok(());
        }

        call_method(
            env,
            &queue,
            &put_byte,
            &[JValue::Byte(button_index(button) as i8)],
        )?;
        call_method(env, &queue, &put_byte, &[JValue::Byte(i8::from(down))])?;

        for _ in ["dx", "dy", "wheel"] {
            call_method(env, &queue, &put_int, &[JValue::Int(0)])?;
        }

        call_method(
            env,
            &queue,
            &Member::new("java.nio.ByteBuffer", "putLong", "(J)Ljava/nio/ByteBuffer;"),
            &[JValue::Long(nanos)],
        )?;
        call_method(env, &queue, &flip, &[])?;

        Ok(())
    })
}

pub(crate) fn is_key_held(
    env: &mut Env,
    classes: &GameClasses,
    key: i32,
) -> Result<bool, SdkError> {
    let held = classes.call_static(
        env,
        &Member::new("org.lwjgl.input.Keyboard", "isKeyDown", "(I)Z"),
        &[JValue::Int(key)],
    )?;

    Ok(held.z()?)
}

pub(crate) fn press_key(
    env: &mut Env,
    classes: &GameClasses,
    key: i32,
    down: bool,
) -> Result<(), SdkError> {
    env.with_local_frame(16, |env| {
        let queue = classes
            .static_field(
                env,
                &Member::new(
                    "org.lwjgl.input.Keyboard",
                    "readBuffer",
                    "Ljava/nio/ByteBuffer;",
                ),
            )?
            .l()?;

        if queue.is_null() {
            return Err(SdkError::UnexpectedNull {
                member: "Keyboard.readBuffer",
            });
        }

        let nanos = classes
            .call_static(
                env,
                &Member::new("java.lang.System", "nanoTime", "()J"),
                &[],
            )?
            .j()?;

        let put_byte = Member::new("java.nio.ByteBuffer", "put", "(B)Ljava/nio/ByteBuffer;");
        let put_int = Member::new("java.nio.ByteBuffer", "putInt", "(I)Ljava/nio/ByteBuffer;");
        let flip = Member::new("java.nio.Buffer", "flip", "()Ljava/nio/Buffer;");

        call_method(
            env,
            &queue,
            &Member::new("java.nio.ByteBuffer", "compact", "()Ljava/nio/ByteBuffer;"),
            &[],
        )?;

        let remaining = call_method(
            env,
            &queue,
            &Member::new("java.nio.Buffer", "remaining", "()I"),
            &[],
        )?
        .i()?;

        if remaining < KEY_EVENT_SIZE {
            call_method(env, &queue, &flip, &[])?;

            return Ok(());
        }

        call_method(env, &queue, &put_int, &[JValue::Int(key)])?;
        call_method(env, &queue, &put_byte, &[JValue::Byte(i8::from(down))])?;
        call_method(env, &queue, &put_int, &[JValue::Int(0)])?;
        call_method(
            env,
            &queue,
            &Member::new("java.nio.ByteBuffer", "putLong", "(J)Ljava/nio/ByteBuffer;"),
            &[JValue::Long(nanos)],
        )?;
        call_method(env, &queue, &put_byte, &[JValue::Byte(0)])?;
        call_method(env, &queue, &flip, &[])?;

        Ok(())
    })
}
