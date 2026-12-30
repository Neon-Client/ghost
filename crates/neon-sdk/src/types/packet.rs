use super::Vec3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InboundPacketKind {
    Join,
    Setback,
    WorldChange,
    Passive,
    Ping,
    Velocity { entity: i32 },
    Explosion,
    Movement { entity: i32, teleport: bool },
    Removal { entities: Vec<i32> },
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutboundPacketKind {
    PlayerMove { position: Option<Vec3> },
    EntityAction,
    Digging,
    UseItem,
    Other,
}
