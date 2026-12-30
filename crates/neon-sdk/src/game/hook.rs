use jni::Env;
use neon_jvm::{DetourResult, Invocation, Member};

use crate::{GameMethod, SdkError, backend};

pub fn hook<F>(env: &mut Env, method: GameMethod, detour: F) -> Result<(), SdkError>
where
    F: for<'local> Fn(&mut Env<'local>, &mut Invocation<'local>) -> DetourResult<'local>
        + Send
        + Sync
        + 'static,
{
    hook_member(env, &backend()?.method(method), detour)
}

pub fn hook_guarded<F>(
    env: &mut Env,
    method: GameMethod,
    guard: fn() -> bool,
    detour: F,
) -> Result<(), SdkError>
where
    F: for<'local> Fn(&mut Env<'local>, &mut Invocation<'local>) -> DetourResult<'local>
        + Send
        + Sync
        + 'static,
{
    let backend = backend()?;

    Ok(neon_jvm::hook_guarded(
        env,
        backend.classes(),
        &backend.method(method),
        guard,
        detour,
    )?)
}

pub fn hook_member<F>(env: &mut Env, member: &Member, detour: F) -> Result<(), SdkError>
where
    F: for<'local> Fn(&mut Env<'local>, &mut Invocation<'local>) -> DetourResult<'local>
        + Send
        + Sync
        + 'static,
{
    Ok(neon_jvm::hook(env, backend()?.classes(), member, detour)?)
}
