use std::{
    cell::RefCell,
    collections::VecDeque,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, ThreadId},
    time::{Duration, Instant},
};

use jni::Env;
use neon_jvm::{Member, call_string};
use neon_sdk::{
    InboundPacketKind, Minecraft, OutboundPacketKind, Packet, ReceivePacket, SdkError, SendPacket,
    Vec3,
};
use parking_lot::Mutex;

use crate::feature;

static INBOUND: Mutex<VecDeque<Delayed>> = Mutex::new(VecDeque::new());
static OUTBOUND: Mutex<Outbound> = Mutex::new(Outbound {
    packets: VecDeque::new(),
    sent: None,
});
static MAIN_THREAD: OnceLock<ThreadId> = OnceLock::new();
static EPOCH: OnceLock<Instant> = OnceLock::new();
static INBOUND_NON_EMPTY: AtomicBool = AtomicBool::new(false);
static LAST_INBOUND_DRAIN_MS: AtomicU64 = AtomicU64::new(0);

neon_tls::local! {
    static DEFERRED_INBOUND: RefCell<Vec<Packet>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Inbound,
    Outbound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delayer {
    AutoBlock,
    Backtrack,
    LagRange,
    Velocity,
    Blink,
}

struct Delayed {
    packet: Packet,
    kind: Option<InboundPacketKind>,
    position: Option<Vec3>,
    delayers: u8,
    held: Instant,
}

struct Outbound {
    packets: VecDeque<Delayed>,
    sent: Option<Vec3>,
}

impl Delayer {
    const ALL: [Self; 5] = [
        Self::AutoBlock,
        Self::Backtrack,
        Self::LagRange,
        Self::Velocity,
        Self::Blink,
    ];

    fn bit(self) -> u8 {
        1 << self as u8
    }
}

impl Delayed {
    fn inbound(packet: Packet, kind: InboundPacketKind, delayers: u8) -> Self {
        Self {
            packet,
            kind: Some(kind),
            position: None,
            delayers,
            held: Instant::now(),
        }
    }

    fn outbound(packet: Packet, position: Option<Vec3>, delayers: u8) -> Self {
        Self {
            packet,
            kind: None,
            position,
            delayers,
            held: Instant::now(),
        }
    }
}

pub fn hold_inbound(delayer: Delayer, event: &mut ReceivePacket) {
    let mut inbound = INBOUND.lock();

    match event.hold() {
        Some(packet) => {
            inbound.push_back(Delayed::inbound(packet, event.kind.clone(), delayer.bit()));
            INBOUND_NON_EMPTY.store(true, Ordering::Release);
        }

        None => {
            if let Some(last) = inbound.back_mut() {
                last.delayers |= delayer.bit();
            }
        }
    }
}

pub fn hold_outbound(delayer: Delayer, event: &mut SendPacket) {
    let mut outbound = OUTBOUND.lock();
    let position = match event.kind {
        OutboundPacketKind::PlayerMove { position } => position,
        _ => None,
    };

    match event.hold() {
        Some(packet) => {
            outbound
                .packets
                .push_back(Delayed::outbound(packet, position, delayer.bit()));
        }

        None => {
            if let Some(last) = outbound.packets.back_mut() {
                last.delayers |= delayer.bit();
            }
        }
    }
}

pub fn release(direction: Direction, delayer: Delayer) {
    release_older(direction, delayer, Duration::ZERO);
}

pub fn release_older(direction: Direction, delayer: Delayer, age: Duration) {
    let now = Instant::now();
    let clear = |packets: &mut VecDeque<Delayed>| {
        for delayed in packets
            .iter_mut()
            .take_while(|delayed| now.saturating_duration_since(delayed.held) >= age)
        {
            delayed.delayers &= !delayer.bit();
        }
    };

    match direction {
        Direction::Inbound => clear(&mut INBOUND.lock()),
        Direction::Outbound => clear(&mut OUTBOUND.lock().packets),
    }
}

pub fn is_holding(direction: Direction, delayer: Delayer) -> bool {
    let holds = |packets: &VecDeque<Delayed>| {
        packets
            .iter()
            .any(|delayed| delayed.delayers & delayer.bit() != 0)
    };

    match direction {
        Direction::Inbound => holds(&INBOUND.lock()),
        Direction::Outbound => holds(&OUTBOUND.lock().packets),
    }
}

pub fn has_inbound() -> bool {
    !INBOUND.lock().is_empty()
}

pub fn sent_position() -> Option<Vec3> {
    OUTBOUND.lock().sent
}

pub fn drain_now(env: &mut Env) -> Result<(), SdkError> {
    drain(env)
}

#[inline(never)]
pub fn process_after_dispatch(packets: Vec<Packet>) {
    DEFERRED_INBOUND.with_borrow_mut(|deferred| deferred.extend(packets));
}

#[inline(never)]
pub(crate) fn process_deferred(env: &mut Env) -> Result<(), SdkError> {
    for packet in DEFERRED_INBOUND.take() {
        if let Err(error) = packet.process(env) {
            let Some(java_err) = take_java_exception(env) else {
                return Err(error);
            };

            if !is_thread_exit_exception(&java_err) {
                log::debug!("Lag manager skipped deferred inbound packet: {java_err}");
            }
        }
    }

    Ok(())
}

pub(crate) fn receive(event: &mut ReceivePacket) {
    let clears_all = matches!(
        event.kind,
        InboundPacketKind::Join | InboundPacketKind::Setback
    );

    if clears_all {
        let mut outbound = OUTBOUND.lock();

        for delayed in &mut outbound.packets {
            delayed.delayers = 0;
        }

        if event.kind == InboundPacketKind::Join {
            outbound.sent = None;
        }
    }

    let mut inbound = INBOUND.lock();

    if clears_all {
        for delayed in inbound.iter_mut() {
            delayed.delayers = 0;
        }
    }

    if inbound.is_empty() {
        return;
    }

    if let Some(packet) = event.hold() {
        inbound.push_back(Delayed::inbound(packet, event.kind.clone(), 0));
        INBOUND_NON_EMPTY.store(true, Ordering::Release);
    }
}

pub(crate) fn send(env: &mut Env, event: &mut SendPacket) -> Result<(), SdkError> {
    let on_main_thread = is_main_thread();
    let mut outbound = OUTBOUND.lock();

    if on_main_thread {
        flush(env, &mut outbound)?;
    }

    if event.packet().is_none() {
        return Ok(());
    }

    let position = match event.kind {
        OutboundPacketKind::PlayerMove { position } => position,
        _ => None,
    };

    if !outbound.packets.is_empty() || (!on_main_thread && inbound_active_recently()) {
        if let Some(packet) = event.hold() {
            outbound
                .packets
                .push_back(Delayed::outbound(packet, position, 0));
        }

        return Ok(());
    }

    if position.is_some() {
        outbound.sent = position;
    }

    Ok(())
}

pub(crate) fn drain(env: &mut Env) -> Result<(), SdkError> {
    record_main_thread();
    flush_outbound(env)?;

    if !has_released_inbound() {
        return Ok(());
    }

    Minecraft::get(env)?.run_queued_packets(env)?;

    let mut processed = false;
    let mut result = Ok(());

    while let Some(delayed) = pop_released_inbound() {
        processed = true;

        if let Some(kind) = &delayed.kind {
            feature::release_packet(env, kind);
        }

        if let Err(error) = delayed.packet.process(env) {
            if let Some(java_err) = take_java_exception(env) {
                if !is_thread_exit_exception(&java_err) {
                    log::debug!("Lag manager skipped inbound packet: {java_err}");
                }
            } else {
                result = Err(error);
                break;
            }
        }
    }

    if processed {
        record_inbound_drain();
    }

    let inbound = INBOUND.lock();

    INBOUND_NON_EMPTY.store(!inbound.is_empty(), Ordering::Release);

    result
}

fn has_released_inbound() -> bool {
    INBOUND
        .lock()
        .front()
        .is_some_and(|delayed| delayed.delayers == 0)
}

fn pop_released_inbound() -> Option<Delayed> {
    let mut inbound = INBOUND.lock();

    if inbound.front()?.delayers != 0 {
        return None;
    }

    inbound.pop_front()
}

pub(crate) fn frame(env: &mut Env) -> Result<(), SdkError> {
    record_main_thread();
    flush_outbound(env)
}

pub(crate) fn shut_down(env: &mut Env) -> Result<(), SdkError> {
    record_main_thread();

    for delayer in Delayer::ALL {
        release(Direction::Inbound, delayer);
        release(Direction::Outbound, delayer);
    }

    let result = drain(env);

    clear();
    result
}

pub(crate) fn clear() {
    let inbound = std::mem::take(&mut *INBOUND.lock());
    let outbound = std::mem::take(&mut OUTBOUND.lock().packets);

    drop(inbound);
    drop(outbound);
    INBOUND_NON_EMPTY.store(false, Ordering::Release);
    OUTBOUND.lock().sent = None;
}

fn flush_outbound(env: &mut Env) -> Result<(), SdkError> {
    flush(env, &mut OUTBOUND.lock())
}

fn flush(env: &mut Env, outbound: &mut Outbound) -> Result<(), SdkError> {
    while outbound
        .packets
        .front()
        .is_some_and(|delayed| delayed.delayers == 0)
    {
        let Some(delayed) = outbound.packets.pop_front() else {
            break;
        };

        if delayed.position.is_some() {
            outbound.sent = delayed.position;
        }

        if let Err(error) = delayed.packet.send(env) {
            if let Some(java_err) = take_java_exception(env) {
                if !is_thread_exit_exception(&java_err) {
                    log::debug!("Lag manager skipped outbound packet: {java_err}");
                }
            } else {
                return Err(error);
            }
        }
    }

    Ok(())
}

fn record_main_thread() {
    let _ = MAIN_THREAD.set(thread::current().id());
}

fn is_main_thread() -> bool {
    MAIN_THREAD
        .get()
        .is_none_or(|&main| main == thread::current().id())
}

fn epoch_millis() -> u64 {
    let start = EPOCH.get_or_init(Instant::now);

    start.elapsed().as_millis().min(u128::from(u64::MAX - 1)) as u64 + 1
}

fn record_inbound_drain() {
    LAST_INBOUND_DRAIN_MS.store(epoch_millis(), Ordering::Release);
}

fn inbound_active_recently() -> bool {
    if INBOUND_NON_EMPTY.load(Ordering::Acquire) {
        return true;
    }

    let last = LAST_INBOUND_DRAIN_MS.load(Ordering::Acquire);

    if last == 0 {
        return false;
    }

    epoch_millis().saturating_sub(last) <= Duration::from_millis(500).as_millis() as u64
}

pub(crate) fn take_java_exception(env: &mut Env) -> Option<String> {
    let throwable = env.exception_occurred()?;

    env.exception_clear();

    let text = call_string(
        env,
        &throwable,
        &Member::new("java.lang.Object", "toString", "()Ljava/lang/String;"),
    )
    .ok()
    .flatten();

    env.exception_clear();

    Some(text.unwrap_or_else(|| "Unknown Java exception".to_owned()))
}

pub(crate) fn is_thread_exit_exception(message: &str) -> bool {
    message.contains("ThreadQuickExitException")
        || message.contains("RunningOnDifferentThreadException")
}
