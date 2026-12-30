use jni::Env;

use crate::{Handle, InboundPacketKind, OutboundPacketKind, SdkError, Vec3, backend, events};

pub struct Packet {
    connection: Handle,
    packet: Handle,
}

impl Packet {
    pub(crate) fn new(connection: Handle, packet: Handle) -> Self {
        Self { connection, packet }
    }

    pub(crate) fn inbound_kind(&self, env: &mut Env) -> Result<InboundPacketKind, SdkError> {
        backend()?.inbound_packet_kind(env, &self.packet)
    }

    pub(crate) fn outbound_kind(&self, env: &mut Env) -> Result<OutboundPacketKind, SdkError> {
        backend()?.outbound_packet_kind(env, &self.packet)
    }

    pub fn position(&self, env: &mut Env, base: Vec3) -> Result<Option<Vec3>, SdkError> {
        backend()?.packet_position(env, &self.packet, base)
    }

    pub fn velocity(&self, env: &mut Env) -> Result<Option<Vec3>, SdkError> {
        backend()?.packet_velocity(env, &self.packet)
    }

    pub fn scale_velocity(
        &self,
        env: &mut Env,
        horizontal: f64,
        vertical: f64,
    ) -> Result<bool, SdkError> {
        backend()?.packet_scale_velocity(env, &self.packet, horizontal, vertical)
    }

    pub fn process(&self, env: &mut Env) -> Result<(), SdkError> {
        backend()?.process_packet(env, &self.connection, &self.packet)
    }

    pub fn send(&self, env: &mut Env) -> Result<(), SdkError> {
        let backend = backend()?;

        events::releasing(|| backend.send_packet(env, &self.connection, &self.packet))
    }
}
