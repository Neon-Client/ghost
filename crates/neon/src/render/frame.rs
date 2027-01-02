use std::{
    ops::ControlFlow,
    sync::atomic::{AtomicBool, Ordering},
};

use jni::Env;
use parking_lot::Mutex;

use crate::{
    feature,
    game::items,
    menu,
    render::{
        RenderError,
        gpu::{Renderer, Surface},
        platform, world,
    },
    unload,
};

static RENDERER: Mutex<Option<RenderThreadOnly<Renderer>>> = Mutex::new(None);
static FRAME_RECORDED: AtomicBool = AtomicBool::new(false);
static HUD_PENDING: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);

pub(crate) fn activate() {
    READY.store(true, Ordering::SeqCst);
}

pub(super) fn is_active() -> bool {
    READY.load(Ordering::SeqCst)
}

struct RenderThreadOnly<T>(T);

unsafe impl<T> Send for RenderThreadOnly<T> {}

pub(super) fn draw_world(
    env: &mut Env,
    surface: impl FnOnce(&mut Env) -> Result<Surface, RenderError>,
    mask: impl FnOnce(&mut Env) -> Result<Option<Surface>, RenderError>,
) {
    static REPORTED: AtomicBool = AtomicBool::new(false);

    if !READY.load(Ordering::SeqCst) || unload::requested() {
        return;
    }

    if let Err(error) = try_draw_world(env, surface, mask)
        && !REPORTED.swap(true, Ordering::SeqCst)
    {
        log::error!("Cannot draw into the world: {error} ({error:?})");
    }
}

pub(super) fn draw_hud(
    env: &mut Env,
    surface: impl FnOnce(&mut Env) -> Result<Surface, RenderError>,
) {
    if !READY.load(Ordering::SeqCst)
        || unload::requested()
        || !HUD_PENDING.swap(false, Ordering::SeqCst)
    {
        return;
    }

    match surface(env) {
        Ok(surface) => {
            FRAME_RECORDED.store(true, Ordering::SeqCst);
            report_hud(try_draw_hud(env, surface));
        }

        Err(error) => {
            HUD_PENDING.store(true, Ordering::SeqCst);
            report_hud(Err(error));
        }
    }
}

pub(super) fn draw_overlay(
    env: &mut Env,
    surface: impl Fn(&mut Env) -> Result<Surface, RenderError>,
) -> ControlFlow<()> {
    static REPORTED: AtomicBool = AtomicBool::new(false);

    let recorded = FRAME_RECORDED.swap(false, Ordering::SeqCst);
    let hud_pending = HUD_PENDING.swap(false, Ordering::SeqCst);

    if !READY.load(Ordering::SeqCst) {
        return ControlFlow::Break(());
    }

    if unload::requested() {
        if recorded {
            return ControlFlow::Continue(());
        }

        shut_down(env);

        return ControlFlow::Break(());
    }

    feature::frame(env);

    if let Err(error) = items::render_icons(env) {
        log::error!("Cannot render the item icons: {error}");
    }

    if let Err(error) = try_draw_overlay(env, surface, hud_pending) {
        if !REPORTED.swap(true, Ordering::SeqCst) {
            log::error!("Cannot draw the overlay: {error} ({error:?})");
        }

        if let Err(error) = menu::close(env) {
            log::error!("Cannot give the mouse back: {error}");
        }
    }

    ControlFlow::Continue(())
}

fn try_draw_world(
    env: &mut Env,
    surface: impl FnOnce(&mut Env) -> Result<Surface, RenderError>,
    mask: impl FnOnce(&mut Env) -> Result<Option<Surface>, RenderError>,
) -> Result<(), RenderError> {
    let Some(world) = world::collect(env)? else {
        return Ok(());
    };

    HUD_PENDING.store(true, Ordering::SeqCst);

    let surface = surface(env)?;

    if surface.extent.contains(&0) {
        return Ok(());
    }

    let mask = if world.highlight.is_active() {
        mask(env)?
    } else {
        None
    };

    with_renderer(env, surface, |renderer| {
        FRAME_RECORDED.store(true, Ordering::SeqCst);
        renderer.render_world(surface, mask, &world)
    })
}

fn try_draw_hud(env: &mut Env, surface: Surface) -> Result<(), RenderError> {
    if surface.extent.contains(&0) {
        return Ok(());
    }

    with_renderer(env, surface, |renderer| renderer.render_hud(surface))?;

    neon_sdk::render_hud_items(env)?;

    Ok(())
}

fn report_hud(result: Result<(), RenderError>) {
    static REPORTED: AtomicBool = AtomicBool::new(false);

    if let Err(error) = result
        && !REPORTED.swap(true, Ordering::SeqCst)
    {
        log::error!("Cannot draw the HUD: {error} ({error:?})");
    }
}

fn try_draw_overlay(
    env: &mut Env,
    acquire_surface: impl Fn(&mut Env) -> Result<Surface, RenderError>,
    hud_pending: bool,
) -> Result<(), RenderError> {
    let mut surface = acquire_surface(env)?;

    if surface.extent.contains(&0) {
        return Ok(());
    }

    if hud_pending {
        report_hud(try_draw_hud(env, surface));
        surface = acquire_surface(env)?;
    }

    let events = if menu::is_open() {
        if let Err(error) = menu::keep_ungrabbed(env) {
            log::error!("cannot keep the mouse released: {error}");
        }

        menu::INPUT.drain().events
    } else {
        Vec::new()
    };

    with_renderer(env, surface, |renderer| {
        renderer.render_overlay(surface, events)
    })
}

fn with_renderer<T>(
    env: &mut Env,
    surface: Surface,
    render: impl FnOnce(&mut Renderer) -> Result<T, RenderError>,
) -> Result<T, RenderError> {
    let mut renderer = RENDERER.lock();

    let renderer = match &mut *renderer {
        Some(renderer) => &mut renderer.0,

        None => {
            let device = platform::create_device(env, surface.target.api())?;
            let created = Renderer::new(device, surface.format)?;
            &mut renderer.insert(RenderThreadOnly(created)).0
        }
    };

    render(renderer)
}

fn shut_down(env: &mut Env) {
    READY.store(false, Ordering::SeqCst);
    neon_jvm::disable_all();

    if let Err(error) = platform::wait_idle(env) {
        log::error!("cannot wait for the GPU: {error}");
    }

    RENDERER.lock().take();
    neon_sdk_legacy::release_render_resources();

    if let Err(error) = menu::close(env) {
        log::error!("cannot give the mouse back: {error}");
    }

    feature::shut_down(env);

    let _ = crate::SHUTDOWN.set(());
}
