use std::{
    fs, thread,
    time::{Duration, Instant},
};

pub use error::BootstrapError;
use neon_jvm::get_running_vm;
use neon_mapping::UnloadStatus;

use crate::{feature, game, render, unload};

mod detect;
mod error;
mod logger;

pub fn bootstrap() -> bool {
    #[cfg(target_os = "windows")]
    if !neon_mapping::runtime::is_active() {
        std::process::exit(0);
    }

    if let Err(error) = unload::initialize_report() {
        eprintln!("Neon cannot initialize unload reporting: {error}");
        return false;
    }

    logger::init();

    neon_jvm::disable_all();

    match std::panic::catch_unwind(start) {
        Ok(Ok(())) => {
            render::activate();
            neon_jvm::enable_all();
            wait_for_shutdown();
        }

        Ok(Err(error)) => log::error!("Neon failed to start: {error} ({error:?})"),
        Err(_) => log::error!("Neon worker panicked"),
    }

    let result = teardown();

    if let Err(error) = &result {
        log::error!("Neon cannot finish shutdown: {error} ({error:?})");

        let status = if matches!(error, BootstrapError::Jvm(_)) {
            UnloadStatus::HookRemovalFailed
        } else {
            UnloadStatus::ResourceReleaseFailed
        };

        unload::status(status, 0);
    }

    logger::shutdown();
    result.is_ok()
}

fn wait_for_shutdown() {
    let request = unload::request_file();
    let mut deadline = None;
    let mut reported = false;

    while crate::SHUTDOWN.get().is_none() {
        if fs::remove_file(&request).is_ok() {
            unload::request();
            deadline = None;
            reported = false;
        }

        if unload::requested() {
            let deadline = deadline.get_or_insert_with(|| Instant::now() + Duration::from_secs(5));

            if !reported && Instant::now() >= *deadline {
                reported = true;
                unload::status(UnloadStatus::RenderTimeout, 0);
                log::error!(
                    "Waiting for the render thread to resume before releasing graphics resources"
                );
            }
        }

        thread::sleep(Duration::from_millis(100));
    }
}

fn start() -> Result<(), BootstrapError> {
    let (vm, backend) = detect::game()?;
    let _ = fs::remove_file(unload::request_file());

    neon_sdk::install(backend)?;
    vm.attach_current_thread_for_scope(crate::setup)
}

fn teardown() -> Result<(), BootstrapError> {
    let Ok(vm) = get_running_vm() else {
        return Ok(());
    };

    vm.attach_current_thread_for_scope(|env| {
        neon_jvm::unhook_all(env)?;

        crate::input::uninstall();
        game::lag::clear();
        game::items::release();
        neon_sdk::clear_handlers();
        feature::release();
        neon_sdk::release_backend();
        neon_jvm::release_classes();
        neon_sdk_legacy::release_libraries();
        render::release_libraries()?;
        Ok(())
    })
}
