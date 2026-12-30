use jni::Env;
use neon_jvm::{DetourError, Invocation, Outcome, Value};

use super::{Event, Registry, sealed::Hooked};
use crate::{GameMethod, InboundPacketKind, Packet};

pub struct ReceivePacket {
    pub kind: InboundPacketKind,
    packet: Option<Packet>,
}

impl ReceivePacket {
    pub fn packet(&self) -> Option<&Packet> {
        self.packet.as_ref()
    }

    pub fn hold(&mut self) -> Option<Packet> {
        self.packet.take()
    }
}

impl Event for ReceivePacket {}

impl Hooked for ReceivePacket {
    const METHOD: GameMethod = GameMethod::ReceivePacket;

    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<ReceivePacket> = Registry::new();

        &REGISTRY
    }

    fn detour<'local>(
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
    ) -> Result<Outcome<'local>, DetourError> {
        let (Some(connection), Some(Value::Object(packet))) =
            (invocation.receiver(), invocation.arguments().get(1))
        else {
            return Ok(Outcome::Proceed);
        };

        if packet.is_null() {
            return Ok(Outcome::Proceed);
        }

        let packet = Packet::new(env.new_global_ref(connection)?, env.new_global_ref(packet)?);
        let kind = packet.inbound_kind(env)?;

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
