#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct BlockState(pub i32);

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Bed {
    pub head: BlockPos,
    pub foot: BlockPos,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum BlockKind {
    Wool,
    Planks,
    Terracotta,
    StainedGlass,
    Glass,
    Clay,
    EndStone,
    Ladder,
    Obsidian,
    Ice,
    PackedIce,
    Other,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum AmbientOcclusion {
    Off,
    Minimum,
    Maximum,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub name: String,
}

impl BlockPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    pub const fn offset(self, x: i32, y: i32, z: i32) -> Self {
        Self::new(self.x + x, self.y + y, self.z + z)
    }

    pub const fn neighbors(self) -> [Self; 6] {
        [
            self.offset(0, -1, 0),
            self.offset(0, 1, 0),
            self.offset(0, 0, -1),
            self.offset(0, 0, 1),
            self.offset(-1, 0, 0),
            self.offset(1, 0, 0),
        ]
    }

    pub fn chebyshev_distance(self, other: Self) -> i32 {
        (self.x - other.x)
            .abs()
            .max((self.y - other.y).abs())
            .max((self.z - other.z).abs())
    }
}
