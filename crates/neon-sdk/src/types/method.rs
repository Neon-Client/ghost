#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameMethod {
    GameTick,
    Frame,
    BeforeHand,
    AfterHand,
    SendChatMessage,
    BlockReach,
    EntityReach,
    ReceivePacket,
    SendPacket,
    AttackEntity,
    AttackSlowdown,
    SetSprinting,
    AdvanceTimer,
}
