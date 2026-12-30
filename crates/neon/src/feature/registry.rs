use std::{
    any::{Any, TypeId},
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use jni::Env;
use neon_sdk::{
    AdvanceTimer, AttackEntity, AttackPhase, AttackSlowdown, BlockReach, EntityReach, GameTick,
    InboundPacketKind, InventoryMove, LegacyRaytrace, MovementInputOverride, ReceivePacket,
    ScreenKind, SdkError, SendChatMessage, SendPacket,
};
use neon_ui::Ui;
use parking_lot::{Mutex, MutexGuard, RwLock};

use crate::{
    feature::{Feature, Metadata, WorldFrame},
    game::{lag, rotation},
    input::Key,
    render::Scene,
};

static ENTRIES: RwLock<Option<Arc<[Entry]>>> = RwLock::new(None);

neon_tls::local! {
    static DISPATCHING: RefCell<Vec<*const Entry>> = const { RefCell::new(Vec::new()) };
}

pub fn release() {
    let entries = ENTRIES.write().take();

    drop(entries);
}

pub struct Entry {
    metadata: Metadata,
    type_id: TypeId,
    feature: Mutex<Box<dyn Feature>>,
    enabled: AtomicBool,
    active: AtomicBool,
    bind: Mutex<Option<Key>>,
    hold: bool,
}

impl Entry {
    fn new(feature: Box<dyn Feature>) -> Self {
        let metadata = feature.metadata();
        let type_id = (&*feature as &dyn Any).type_id();
        let enabled = feature.enabled_by_default();
        let hold = feature.hold_to_activate();

        Self {
            metadata,
            type_id,
            feature: Mutex::new(feature),
            enabled: AtomicBool::new(enabled),
            active: AtomicBool::new(false),
            bind: Mutex::new(None),
            hold,
        }
    }

    pub fn metadata(&self) -> Metadata {
        self.metadata
    }

    pub fn lock(&self) -> MutexGuard<'_, Box<dyn Feature>> {
        self.feature.lock()
    }

    pub fn try_suffix(&self) -> Option<String> {
        self.feature.try_lock().and_then(|feature| feature.suffix())
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    pub fn bind(&self) -> Option<Key> {
        *self.bind.lock()
    }

    pub fn set_bind(&self, key: Option<Key>) {
        *self.bind.lock() = key;
    }
}

pub fn register(features: Vec<Box<dyn Feature>>) {
    let version = neon_sdk::backend()
        .ok()
        .map(|backend| backend.info().version);
    let entries: Arc<[Entry]> = features
        .into_iter()
        .filter(|feature| version.is_none_or(|version| feature.supports(version)))
        .map(Entry::new)
        .collect::<Vec<_>>()
        .into();
    let names: Vec<&'static str> = entries.iter().map(|entry| entry.metadata().name).collect();

    let mut stored = ENTRIES.write();

    if stored.is_some() {
        log::error!("Features were registered twice");
    } else {
        *stored = Some(entries.clone());
        log::debug!("Registered {} features: {}", names.len(), names.join(", "));
    }
}

pub fn entries() -> Arc<[Entry]> {
    ENTRIES.read().clone().unwrap_or_else(|| Arc::from([]))
}

pub fn any_enabled() -> bool {
    entries().iter().any(Entry::is_enabled)
}

pub fn with<T: Feature, R>(action: impl FnOnce(&T) -> R) -> Option<R> {
    let entries = entries();
    let entry = entries
        .iter()
        .find(|entry| entry.type_id == TypeId::of::<T>())?;
    let feature = entry.feature.lock();

    (&**feature as &dyn Any).downcast_ref::<T>().map(action)
}

pub fn disable<T: Feature>() {
    if let Some(entry) = entries()
        .iter()
        .find(|entry| entry.type_id == TypeId::of::<T>())
    {
        entry.set_enabled(false);
    }
}

pub fn with_enabled<T: Feature, R>(action: impl FnOnce(&T) -> R) -> Option<R> {
    let entries = entries();
    let entry = entries
        .iter()
        .find(|entry| entry.type_id == TypeId::of::<T>())?;

    if !entry.is_enabled() {
        return None;
    }

    let feature = entry.feature.lock();

    (&**feature as &dyn Any).downcast_ref::<T>().map(action)
}

pub fn is_enabled<T: Feature>() -> bool {
    entries()
        .iter()
        .find(|entry| entry.type_id == TypeId::of::<T>())
        .is_some_and(Entry::is_enabled)
}

pub fn bound_keys() -> Vec<Key> {
    let mut keys = Vec::new();

    for key in entries().iter().filter_map(Entry::bind) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }

    keys
}

pub fn press(key: Key) {
    for entry in entries().iter().filter(|entry| entry.bind() == Some(key)) {
        entry.set_enabled(entry.hold || !entry.is_enabled());
    }
}

pub fn release_key(key: Key) {
    for entry in entries()
        .iter()
        .filter(|entry| entry.hold && entry.bind() == Some(key))
    {
        entry.set_enabled(false);
    }
}

pub fn overlay(ui: &mut Ui) {
    for entry in entries().iter() {
        entry.feature.lock().on_overlay(ui, entry.is_enabled());
    }
}

pub fn hud(ui: &mut Ui) {
    for entry in entries().iter().filter(|entry| entry.is_enabled()) {
        entry.feature.lock().on_hud(ui);
    }

    for entry in entries().iter().filter(|entry| entry.is_enabled()) {
        entry.feature.lock().on_hud_foreground(ui);
    }
}

pub fn install(env: &mut Env) -> Result<(), SdkError> {
    log::debug!("Installing feature event hooks");

    neon_sdk::on::<GameTick, _>(env, |env, event| {
        for entry in entries().iter() {
            let enabled = entry.is_enabled();

            if entry.active.swap(enabled, Ordering::SeqCst) && !enabled {
                shut_down_entry(env, entry);
            }
        }

        dispatch(env, |feature, env| feature.on_pre_tick(env, event));

        if !event.is_cancelled() {
            dispatch(env, |feature, env| feature.on_tick(env));
            rotation::tick();
        }

        manage(env, lag::drain);

        Ok(())
    })?;

    neon_sdk::on::<SendChatMessage, _>(env, |env, event| {
        dispatch(env, |feature, env| feature.on_send_chat(env, event));

        Ok(())
    })?;

    neon_sdk::on::<EntityReach, _>(env, |env, event| {
        dispatch(env, |feature, env| feature.on_entity_reach(env, event));

        Ok(())
    })?;

    neon_sdk::on::<LegacyRaytrace, _>(env, |env, _| {
        dispatch(env, |feature, env| feature.on_legacy_raytrace(env));

        Ok(())
    })?;

    neon_sdk::on::<BlockReach, _>(env, |env, event| {
        dispatch(env, |feature, env| feature.on_block_reach(env, event));

        Ok(())
    })?;

    neon_sdk::on::<AttackEntity, _>(env, |env, event| {
        match event.phase {
            AttackPhase::Pre => dispatch(env, |feature, env| feature.on_attack(env, event)),
            AttackPhase::Post => dispatch(env, |feature, env| feature.on_post_attack(env, event)),
        }

        Ok(())
    })?;

    neon_sdk::on::<AttackSlowdown, _>(env, |env, event| {
        dispatch(env, |feature, env| feature.on_attack_slowdown(env, event));

        Ok(())
    })?;

    neon_sdk::on::<InventoryMove, _>(env, |env, event| {
        if event.screen == ScreenKind::None {
            event.allow = crate::menu::is_open();

            return Ok(());
        }

        dispatch(env, |feature, env| feature.on_inventory_move(env, event));

        Ok(())
    })?;

    neon_sdk::on::<AdvanceTimer, _>(env, |env, event| {
        dispatch(env, |feature, env| feature.on_advance_timer(env, event));

        Ok(())
    })?;

    neon_sdk::on::<ReceivePacket, _>(env, |env, event| {
        dispatch(env, |feature, env| feature.on_receive_packet(env, event));
        manage(env, lag::process_deferred);
        lag::receive(event);

        Ok(())
    })?;

    neon_sdk::on::<SendPacket, _>(env, |env, event| {
        dispatch(env, |feature, env| feature.on_send_packet(env, event));
        manage(env, |env| lag::send(env, event));

        Ok(())
    })?;

    neon_sdk::install_player_hooks(env)?;
    neon_sdk::install_velocity_hook(env)?;
    neon_sdk::install_camera_hooks(env)?;
    neon_sdk::install_freecam_hooks(env)?;
    neon_sdk::install_nametag_filter(env)?;
    neon_sdk::install_entity_highlight(env)?;
    neon_sdk::install_hud_item_renderer(env)?;
    neon_sdk::install_block_filter(env)?;
    neon_sdk::install_full_bright(env)?;

    log::debug!("Installed feature, player, velocity, nametag, highlight, and block filter hooks");

    Ok(())
}

pub fn shut_down(env: &mut Env) {
    log::debug!("Shutting down features and lag manager");

    if let Err(error) = rotation::shut_down(env) {
        log::error!("Rotation manager failed to shut down: {error} ({error:?})");
    }

    neon_sdk::set_movement_input_override(MovementInputOverride::default());
    neon_sdk::set_item_use_movement(None);
    neon_sdk::set_block_animation(false);
    neon_sdk::set_ignore_horizontal_velocity(false);
    neon_sdk::set_camera_override(neon_sdk::CameraOverride::default());
    neon_sdk::set_freecam_active(false);
    neon_sdk::clear_hidden_nametags();
    neon_sdk::clear_entity_highlights();
    neon_sdk::clear_visible_blocks();
    neon_sdk::set_full_bright(false);
    crate::game::hud_items::clear();

    for entry in entries().iter() {
        if entry.active.swap(false, Ordering::SeqCst) || entry.is_enabled() {
            shut_down_entry(env, entry);
        }
    }

    manage(env, lag::shut_down);
}

fn shut_down_entry(env: &mut Env, entry: &Entry) {
    let address: *const Entry = entry;

    DISPATCHING.with_borrow_mut(|dispatching| dispatching.push(address));

    let result = entry.feature.lock().on_disable(env);

    DISPATCHING.with_borrow_mut(|dispatching| dispatching.pop());

    if let Err(error) = result {
        log::error!(
            "{} failed to shut down: {error} ({error:?})",
            entry.metadata().name
        );
    }
}

pub fn release_packet(env: &mut Env, kind: &InboundPacketKind) {
    dispatch(env, |feature, env| feature.on_release_packet(env, kind));
}

pub fn frame(env: &mut Env) {
    dispatch(env, |feature, env| feature.on_frame(env));

    if let Err(error) = rotation::frame(env) {
        log::error!("Rotation manager failed: {error} ({error:?})");
    }

    manage(env, lag::frame);
}

pub fn render_world(env: &mut Env, frame: &WorldFrame, scene: &mut Scene) {
    dispatch(env, |feature, env| {
        feature.on_render_world(env, frame, scene)
    });
}

fn manage(env: &mut Env, action: impl FnOnce(&mut Env) -> Result<(), SdkError>) {
    if let Err(error) = action(env) {
        if let Some(java_err) = lag::take_java_exception(env) {
            log::error!("Lag manager failed: {java_err}");
        } else {
            log::error!("Lag manager failed: {error} ({error:?})");
        }
    }
}

#[inline(never)]
fn dispatch(
    env: &mut Env,
    mut handle: impl FnMut(&mut dyn Feature, &mut Env) -> Result<(), SdkError>,
) {
    for entry in entries().iter().filter(|entry| entry.is_enabled()) {
        let address: *const Entry = entry;

        if DISPATCHING.with_borrow(|dispatching| dispatching.contains(&address)) {
            continue;
        }

        DISPATCHING.with_borrow_mut(|dispatching| dispatching.push(address));

        let result = handle(&mut **entry.feature.lock(), env);

        DISPATCHING.with_borrow_mut(|dispatching| dispatching.pop());

        if let Err(error) = result {
            entry.set_enabled(false);
            log::error!("Disabled {}: {error} ({error:?})", entry.metadata().name);
        }
    }
}
