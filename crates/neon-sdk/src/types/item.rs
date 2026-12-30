#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Enchantment {
    Protection,
    Sharpness,
    Knockback,
    FireAspect,
    Efficiency,
    Unbreaking,
    Power,
    Punch,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ItemKind {
    Sword,
    Bow,
    Crossbow,
    Trident,
    SplashPotion,
    ExperienceBottle,
    Snowball,
    Egg,
    EnderPearl,
    WindCharge,
    Block,
    Other,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Hand {
    Main,
    Off,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum EquipmentSlot {
    MainHand,
    OffHand,
    Head,
    Chest,
    Legs,
    Feet,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct ItemEnchantment {
    pub id: String,
    pub level: i32,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct PotionEffect {
    pub id: String,
    pub amplifier: i32,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum CrossbowProjectile {
    Arrow,
    Firework,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct ItemInfo {
    pub id: String,
    pub name: String,
    pub places_block: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct ItemIcon {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Vec<u32>>,
    pub sequence: Vec<IconFrame>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct IconFrame {
    pub frame: usize,
    pub ticks: u32,
}

impl ItemIcon {
    pub fn from_sheet(
        sheet: &[u32],
        sheet_width: u32,
        width: u32,
        height: u32,
        sequence: &[IconFrame],
    ) -> Option<Self> {
        if width == 0 || height == 0 || sheet_width < width {
            return None;
        }

        let columns = (sheet_width / width) as usize;
        let rows = sheet.len() / sheet_width as usize / height as usize;

        let total = columns * rows;

        let sequence = if sequence.is_empty() {
            &[IconFrame { frame: 0, ticks: 1 }]
        } else {
            sequence
        };

        let mut used: Vec<usize> = Vec::new();
        let mut frames = Vec::new();

        let sequence = sequence
            .iter()
            .filter(|step| step.frame < total)
            .map(|step| {
                let frame = used
                    .iter()
                    .position(|&index| index == step.frame)
                    .unwrap_or_else(|| {
                        let left = (step.frame % columns) as u32 * width;
                        let top = (step.frame / columns) as u32 * height;

                        frames.push(
                            (top..top + height)
                                .flat_map(|y| {
                                    let start = (y * sheet_width + left) as usize;

                                    sheet[start..start + width as usize].iter().copied()
                                })
                                .collect(),
                        );
                        used.push(step.frame);

                        used.len() - 1
                    });

                IconFrame {
                    frame,
                    ticks: step.ticks.max(1),
                }
            })
            .collect::<Vec<_>>();

        if sequence.is_empty() {
            return None;
        }

        Some(Self {
            width,
            height,
            frames,
            sequence,
        })
    }
}
