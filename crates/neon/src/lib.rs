use std::sync::OnceLock;

use jni::Env;

use crate::{
    bootstrap::BootstrapError,
    feature::{
        combat::{
            AimAssistFeature, AntiBotFeature, AutoBlockFeature, AutoClickerFeature,
            BackTrackFeature, KeepSprintFeature, KnockbackDisplacementFeature, LagRangeFeature,
            LegacyRaytraceFeature, NoHitDelayFeature, ReachFeature, TickBaseFeature,
            VelocityFeature,
        },
        miscellaneous::{GameSpeedFeature, GuiMove},
        movement::{BhopFeature, NoJumpDelayFeature, NoSlowFeature, SprintFeature, StrafeFeature},
        player::{
            AutoToolFeature, BlinkFeature, BridgeAssistFeature, FastBreakFeature, RefillFeature,
            ThrowPotFeature,
        },
        visual::{
            BedPlatesFeature, CameraFeature, ESPFeature, FreeLookFeature, FreecamFeature,
            InterfaceFeature, PostProcessFeature, TagsFeature, TargetDisplayFeature,
            TrajectoriesFeature, XRayFeature,
        },
    },
    memory::WipingAllocator,
    ui::notifications::{self, NotificationKind},
};

mod account;
mod bootstrap;
mod config;
mod feature;
mod game;
mod hud;
mod input;
mod memory;
mod menu;
mod render;
mod ui;
mod unload;

static SHUTDOWN: OnceLock<()> = OnceLock::new();

#[global_allocator]
static ALLOCATOR: WipingAllocator = WipingAllocator::new();

#[ctor::ctor(unsafe)]
fn initialize() {
    #[cfg(target_os = "windows")]
    {
        // Keeps RUNTIME_EXPORTS from being removed by dead-code elimination
        std::hint::black_box(&RUNTIME_EXPORTS);

        if !neon_mapping::runtime::activate() {
            return;
        }
    }

    unload::spawn_worker(bootstrap::bootstrap);
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn tls_initialize(config: *mut neon_mapping::TlsConfig) -> u32 {
    unsafe { neon_mapping::runtime::initialize(config) }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn tls_array() -> *mut std::ffi::c_void {
    neon_mapping::runtime::tls_array()
}

#[used]
#[cfg(target_os = "windows")]
static RUNTIME_EXPORTS: neon_mapping::RuntimeExports = neon_mapping::RuntimeExports {
    magic: neon_mapping::EXPORTS_MAGIC,
    tls_initialize,
    tls_array,
};

pub fn setup(env: &mut Env) -> Result<(), BootstrapError> {
    #[cfg(target_os = "windows")]
    if !neon_mapping::runtime::is_active() {
        std::process::exit(0);
    }

    #[rustfmt::skip]
    feature::register(vec![
        // Combat
        Box::new(AimAssistFeature::new()),
        Box::new(AntiBotFeature::new()),
        Box::new(AutoClickerFeature::new()),
        Box::new(VelocityFeature::new()),
        Box::new(NoHitDelayFeature::new()),
        Box::new(AutoBlockFeature::new()),
        Box::new(ReachFeature::new()),
        Box::new(LegacyRaytraceFeature::new()),
        Box::new(KeepSprintFeature::new()),
        Box::new(KnockbackDisplacementFeature::new()),
        Box::new(BackTrackFeature::new()),
        Box::new(LagRangeFeature::new()),
        Box::new(TickBaseFeature::new()),

        // Movement
        Box::new(SprintFeature),
        Box::new(NoJumpDelayFeature::new()),
        Box::new(NoSlowFeature::new()),
        Box::new(StrafeFeature::new()),
        Box::new(BhopFeature::new()),

        // Visual
        Box::new(InterfaceFeature::new()),
        Box::new(PostProcessFeature::new()),
        Box::new(ESPFeature::new()),
        Box::new(TagsFeature::new()),
        Box::new(TargetDisplayFeature::new()),
        Box::new(TrajectoriesFeature::new()),
        Box::new(BedPlatesFeature::new()),
        Box::new(CameraFeature::new()),
        Box::new(FreeLookFeature::new()),
        Box::new(FreecamFeature::new()),
        Box::new(XRayFeature::new()),

        // Player
        Box::new(AutoToolFeature::new()),
        Box::new(FastBreakFeature::new()),
        Box::new(BridgeAssistFeature::new()),
        Box::new(ThrowPotFeature::new()),
        Box::new(BlinkFeature::new()),
        Box::new(RefillFeature::new()),

        // Miscellaneous
        Box::new(GuiMove),
        Box::new(GameSpeedFeature::new()),
    ]);

    log::debug!("Loading config");
    config::load();
    account::load();

    log::debug!("Installing hooks");
    neon_jvm::begin_batch();

    let installed = (|| -> Result<(), BootstrapError> {
        render::install(env)?;
        input::install(env)?;
        feature::install(env)?;
        account::install(env)?;
        Ok(())
    })();

    match installed {
        Ok(()) => neon_jvm::commit_batch()?,

        Err(error) => {
            neon_jvm::abort_batch();
            return Err(error);
        }
    }

    if let Err(error) = game::items::load(env) {
        log::error!("Cannot load the item catalog: {error} ({error:?})");
    }

    log::debug!("Setup complete");
    notifications::push(
        "Neon Loaded",
        format!("Press {} to open the menu", menu::key().label()),
        NotificationKind::Info,
        10.0,
    );
    Ok(())
}
