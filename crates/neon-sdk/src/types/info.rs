use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameVersion {
    V1_7_10,
    V1_8_9,
    V26_2,
    V26_3,
    V26_4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MappingFlavor {
    Notch,
    Srg,
    Mcp,
    Calamus,
    Mojang,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loader {
    Vanilla,
    Forge,
    Fabric,
    NeoForge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameInfo {
    pub version: GameVersion,
    pub mappings: MappingFlavor,
    pub loader: Loader,
}

impl GameVersion {
    pub const fn is_legacy(self) -> bool {
        matches!(self, Self::V1_7_10 | Self::V1_8_9)
    }
}

impl fmt::Display for GameVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::V1_7_10 => "1.7.10",
            Self::V1_8_9 => "1.8.9",
            Self::V26_2 => "26.2",
            Self::V26_3 => "26.3",
            Self::V26_4 => "26.4",
        })
    }
}

impl fmt::Display for GameInfo {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}/{:?}/{:?}",
            self.version, self.mappings, self.loader
        )
    }
}
