use std::{
    cell::Cell,
    ffi::c_void,
    num::NonZeroU64,
    ptr::NonNull,
    sync::atomic::{AtomicPtr, Ordering},
};

use jni::{Env, JValue, objects::JObject};
use neon_jvm::{Member, call_method};
use neon_render::external::{
    CommandBufferHandle, PfnGetInstanceProcAddr, Submission, VkCommandBuffer,
};
use neon_sdk::backend;

use crate::render::RenderError;

static COMMANDS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

pub(super) fn record_into(env: &mut Env, commands: &JObject) -> Result<(), RenderError> {
    COMMANDS.store(
        pointer(env, commands, "VkCommandBuffer")?.as_ptr(),
        Ordering::SeqCst,
    );

    Ok(())
}

pub(super) fn record_into_handle(commands: NonNull<c_void>) {
    COMMANDS.store(commands.as_ptr(), Ordering::SeqCst);
}

pub(super) fn borrowed_submission() -> Submission {
    let last = Cell::new(NonNull::dangling());

    Submission::Borrowed(Box::new(move || {
        if let Some(commands) = NonNull::new(COMMANDS.load(Ordering::SeqCst)) {
            last.set(commands);
        }

        CommandBufferHandle::Vulkan(VkCommandBuffer(last.get()))
    }))
}

pub(super) fn get_instance_proc_addr(env: &mut Env) -> Result<PfnGetInstanceProcAddr, RenderError> {
    let provider = backend()?.classes().call_static_object(
        env,
        &Member::new(
            "org.lwjgl.vulkan.VK",
            "getFunctionProvider",
            "()Lorg/lwjgl/system/FunctionProvider;",
        ),
        &[],
    )?;
    let name = env.new_string("vkGetInstanceProcAddr")?;

    let address = call_method(
        env,
        &provider,
        &Member::new(
            "org.lwjgl.system.FunctionProvider",
            "getFunctionAddress",
            "(Ljava/lang/CharSequence;)J",
        ),
        &[JValue::Object(&name)],
    )?
    .j()?;

    if address == 0 {
        return Err(RenderError::NullHandle {
            handle: "vkGetInstanceProcAddr",
        });
    }

    Ok(unsafe { std::mem::transmute::<usize, PfnGetInstanceProcAddr>(address as usize) })
}

pub(super) fn pointer(
    env: &mut Env,
    object: &JObject,
    handle: &'static str,
) -> Result<NonNull<c_void>, RenderError> {
    let address = call_method(
        env,
        object,
        &Member::new("org.lwjgl.system.Pointer", "address", "()J"),
        &[],
    )?
    .j()?;

    NonNull::new(address as usize as *mut c_void).ok_or(RenderError::NullHandle { handle })
}

pub(super) fn non_zero(value: i64, handle: &'static str) -> Result<NonZeroU64, RenderError> {
    NonZeroU64::new(value as u64).ok_or(RenderError::NullHandle { handle })
}
