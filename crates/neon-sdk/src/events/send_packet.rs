use std::cell::Cell;

use jni::Env;
use neon_jvm::{DetourError, Invocation, Outcome, Value};

use super::{Event, Registry, sealed::Hooked};
use crate::{GameMethod, OutboundPacketKind, Packet};

pub struct SendPacket {
    pub kind: OutboundPacketKind,
    packet: Option<Packet>,
}

impl SendPacket {
    pub fn packet(&self) -> Option<&Packet> {
        self.packet.as_ref()
    }

    pub fn hold(&mut self) -> Option<Packet> {
        self.packet.take()
    }
}

impl Event for SendPacket {}

impl Hooked for SendPacket {
    const METHOD: GameMethod = GameMethod::SendPacket;

    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<SendPacket> = Registry::new();

        &REGISTRY
    }

    fn detour<'local>(
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
    ) -> Result<Outcome<'local>, DetourError> {
        if releasing_now() {
            return Ok(Outcome::Proceed);
        }

        let (Some(connection), Some(Value::Object(packet))) =
            (invocation.receiver(), invocation.arguments().first())
        else {
            return Ok(Outcome::Proceed);
        };

        if packet.is_null() {
            return Ok(Outcome::Proceed);
        }

        let packet = Packet::new(env.new_global_ref(connection)?, env.new_global_ref(packet)?);
        let kind = packet.outbound_kind(env)?;

        let mut event = Self {
            kind,
            packet: Some(packet),
        };

        Self::registry().dispatch(env, &mut event, |event| event.packet.is_none())?;

        Ok(if event.packet.is_none() {
            Outcome::Cancel
        } else {
            Outcome::Proceed
        })
    }
}

neon_tls::local! {
    static RELEASING: Cell<bool> = const { Cell::new(false) };
}

fn releasing_now() -> bool {
    RELEASING.get()
}

pub(crate) fn releasing<T>(release: impl FnOnce() -> T) -> T {
    RELEASING.set(true);

    let result = release();

    RELEASING.set(false);

    result
}
