macro_rules! entity_types {
    ($($variant:ident => $id:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum EntityType {
            $($variant,)*
        }

        impl EntityType {
            pub const ALL: &[Self] = &[$(Self::$variant,)*];

            pub const fn id(self) -> &'static str {
                match self {
                    $(Self::$variant => $id,)*
                }
            }

            pub fn from_id(id: &str) -> Option<Self> {
                match id {
                    $($id => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

entity_types! {
    AcaciaBoat => "acacia_boat",
    AcaciaChestBoat => "acacia_chest_boat",
    Allay => "allay",
    AreaEffectCloud => "area_effect_cloud",
    Armadillo => "armadillo",
    ArmorStand => "armor_stand",
    Arrow => "arrow",
    Axolotl => "axolotl",
    BambooChestRaft => "bamboo_chest_raft",
    BambooRaft => "bamboo_raft",
    Bat => "bat",
    Bee => "bee",
    BirchBoat => "birch_boat",
    BirchChestBoat => "birch_chest_boat",
    Blaze => "blaze",
    BlockDisplay => "block_display",
    Bogged => "bogged",
    Breeze => "breeze",
    BreezeWindCharge => "breeze_wind_charge",
    Camel => "camel",
    CamelHusk => "camel_husk",
    Cat => "cat",
    CaveSpider => "cave_spider",
    CherryBoat => "cherry_boat",
    CherryChestBoat => "cherry_chest_boat",
    ChestMinecart => "chest_minecart",
    Chicken => "chicken",
    Cod => "cod",
    CommandBlockMinecart => "command_block_minecart",
    CopperGolem => "copper_golem",
    Cow => "cow",
    Creaking => "creaking",
    Creeper => "creeper",
    Cushion => "cushion",
    DarkOakBoat => "dark_oak_boat",
    DarkOakChestBoat => "dark_oak_chest_boat",
    Dolphin => "dolphin",
    Donkey => "donkey",
    DragonFireball => "dragon_fireball",
    Drowned => "drowned",
    Egg => "egg",
    ElderGuardian => "elder_guardian",
    EndCrystal => "end_crystal",
    EnderDragon => "ender_dragon",
    EnderPearl => "ender_pearl",
    Enderman => "enderman",
    Endermite => "endermite",
    Evoker => "evoker",
    EvokerFangs => "evoker_fangs",
    ExperienceBottle => "experience_bottle",
    ExperienceOrb => "experience_orb",
    EyeOfEnder => "eye_of_ender",
    FallingBlock => "falling_block",
    Fireball => "fireball",
    FireworkRocket => "firework_rocket",
    FishingBobber => "fishing_bobber",
    Fox => "fox",
    Frog => "frog",
    FurnaceMinecart => "furnace_minecart",
    Ghast => "ghast",
    Giant => "giant",
    GlowItemFrame => "glow_item_frame",
    GlowSquid => "glow_squid",
    Goat => "goat",
    Guardian => "guardian",
    HappyGhast => "happy_ghast",
    Hoglin => "hoglin",
    HopperMinecart => "hopper_minecart",
    Horse => "horse",
    Husk => "husk",
    Illusioner => "illusioner",
    Interaction => "interaction",
    IronGolem => "iron_golem",
    Item => "item",
    ItemDisplay => "item_display",
    ItemFrame => "item_frame",
    JungleBoat => "jungle_boat",
    JungleChestBoat => "jungle_chest_boat",
    LeashKnot => "leash_knot",
    LightningBolt => "lightning_bolt",
    LingeringPotion => "lingering_potion",
    Llama => "llama",
    LlamaSpit => "llama_spit",
    MagmaCube => "magma_cube",
    MangroveBoat => "mangrove_boat",
    MangroveChestBoat => "mangrove_chest_boat",
    Mannequin => "mannequin",
    Marker => "marker",
    Minecart => "minecart",
    Mooshroom => "mooshroom",
    Mule => "mule",
    Nautilus => "nautilus",
    OakBoat => "oak_boat",
    OakChestBoat => "oak_chest_boat",
    Ocelot => "ocelot",
    OminousItemSpawner => "ominous_item_spawner",
    Painting => "painting",
    PaleOakBoat => "pale_oak_boat",
    PaleOakChestBoat => "pale_oak_chest_boat",
    Panda => "panda",
    Parched => "parched",
    Parrot => "parrot",
    Phantom => "phantom",
    Pig => "pig",
    Piglin => "piglin",
    PiglinBrute => "piglin_brute",
    Pillager => "pillager",
    Player => "player",
    PolarBear => "polar_bear",
    PoplarBoat => "poplar_boat",
    PoplarChestBoat => "poplar_chest_boat",
    Pufferfish => "pufferfish",
    Rabbit => "rabbit",
    Ravager => "ravager",
    Salmon => "salmon",
    Sheep => "sheep",
    Shulker => "shulker",
    ShulkerBullet => "shulker_bullet",
    Silverfish => "silverfish",
    Skeleton => "skeleton",
    SkeletonHorse => "skeleton_horse",
    Slime => "slime",
    SmallFireball => "small_fireball",
    Sniffer => "sniffer",
    SnowGolem => "snow_golem",
    Snowball => "snowball",
    SpawnerMinecart => "spawner_minecart",
    SpectralArrow => "spectral_arrow",
    Spider => "spider",
    SplashPotion => "splash_potion",
    SpruceBoat => "spruce_boat",
    SpruceChestBoat => "spruce_chest_boat",
    Squid => "squid",
    Stray => "stray",
    Strider => "strider",
    SulfurCube => "sulfur_cube",
    Tadpole => "tadpole",
    TextDisplay => "text_display",
    Tnt => "tnt",
    TntMinecart => "tnt_minecart",
    TraderLlama => "trader_llama",
    Trident => "trident",
    TropicalFish => "tropical_fish",
    Turtle => "turtle",
    Vex => "vex",
    Villager => "villager",
    Vindicator => "vindicator",
    WanderingTrader => "wandering_trader",
    Warden => "warden",
    WindCharge => "wind_charge",
    Witch => "witch",
    Wither => "wither",
    WitherSkeleton => "wither_skeleton",
    WitherSkull => "wither_skull",
    Wolf => "wolf",
    Zoglin => "zoglin",
    Zombie => "zombie",
    ZombieHorse => "zombie_horse",
    ZombieNautilus => "zombie_nautilus",
    ZombieVillager => "zombie_villager",
    ZombifiedPiglin => "zombified_piglin",
    Unknown => "unknown",
}

impl EntityType {
    pub fn is_animal(self) -> bool {
        matches!(
            self,
            Self::Armadillo
                | Self::Axolotl
                | Self::Bat
                | Self::Camel
                | Self::Cat
                | Self::Chicken
                | Self::Cod
                | Self::Cow
                | Self::Dolphin
                | Self::Donkey
                | Self::Fox
                | Self::Frog
                | Self::GlowSquid
                | Self::Goat
                | Self::Horse
                | Self::Llama
                | Self::Mooshroom
                | Self::Mule
                | Self::Nautilus
                | Self::Ocelot
                | Self::Panda
                | Self::Parrot
                | Self::Pig
                | Self::Pufferfish
                | Self::Rabbit
                | Self::Salmon
                | Self::Sheep
                | Self::Sniffer
                | Self::Squid
                | Self::Tadpole
                | Self::TraderLlama
                | Self::TropicalFish
                | Self::Turtle
                | Self::Wolf
        )
    }
}
