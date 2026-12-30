#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectileKind {
    Arrow,
    EnderPearl,
    Potion,
    ExperienceBottle,
    WindCharge,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Projectile {
    pub kind: ProjectileKind,
    pub grounded: bool,
    pub shooter_id: Option<i32>,
}
