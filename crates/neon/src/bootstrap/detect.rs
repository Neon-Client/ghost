use std::{
    thread,
    time::{Duration, Instant},
};

use jni::{Env, JavaVM};
use neon_jvm::{GameClasses, JvmError, get_running_vm};
use neon_sdk::Backend;
use neon_sdk_legacy::LegacyBackend;
use neon_sdk_v26::ModernBackend;

use super::BootstrapError;

pub(super) fn game() -> Result<(JavaVM, Box<dyn Backend>), BootstrapError> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let vm = retry(deadline, get_running_vm)?;

    let classes = retry(deadline, || game_classes(&vm))?;
    let backend = vm.attach_current_thread_for_scope(|env| backend(env, classes))?;

    Ok((vm, backend))
}

fn retry<T>(
    deadline: Instant,
    mut attempt: impl FnMut() -> Result<T, JvmError>,
) -> Result<T, JvmError> {
    let mut delay = Duration::from_millis(100);

    loop {
        match attempt() {
            Err(_) if Instant::now() < deadline => {
                thread::sleep(delay);
                delay = (delay * 2).min(Duration::from_secs(2));
            }

            outcome => return outcome,
        }
    }
}

fn game_classes(vm: &JavaVM) -> Result<GameClasses, JvmError> {
    vm.attach_current_thread_for_scope(|env| {
        GameClasses::from_game_thread(env, &["Render thread", "Client thread"])
    })
}

fn backend(env: &mut Env, classes: GameClasses) -> Result<Box<dyn Backend>, BootstrapError> {
    if let Some((version, loader)) = neon_sdk_v26::probe(env, &classes)? {
        return Ok(Box::new(ModernBackend::new(classes, version, loader)));
    }

    let (version, flavor, loader) =
        neon_sdk_legacy::probe(env, &classes)?.ok_or(BootstrapError::UnsupportedGame)?;

    Ok(Box::new(
        LegacyBackend::new(classes, version, flavor, loader)
            .ok_or(BootstrapError::UnsupportedMappings { flavor })?,
    ))
}
