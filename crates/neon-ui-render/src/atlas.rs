use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
};

use bytemuck::{Pod, Zeroable};

pub const ATLAS_SIZE: u32 = 4096;

const MAX_SLOT: i32 = 1024;
const MIN_BOX_SIZE: f32 = 2.0;
const MAX_BOX_SIZE: f32 = 4095.0;
const MAX_BAND_OFFSET: u32 = 1 << 25;
const SIZE_STEPS: f32 = 16.0;
const PHASE_STEPS: f32 = 4.0;
const MARGIN: f32 = 2.0;
const GAP: u32 = 1;
const SIZE_MASK: u64 = 0xFFFF;
const PHASE_MASK: u64 = 3;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct AtlasKey(u64);

#[derive(Clone, Copy, Debug, Default)]
struct KeyHasher(u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub uv: [f32; 4],
    pub rect: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct RasterJob {
    pub region: [f32; 4],
    pub slot: [f32; 4],
    pub band_offset: u32,
    pub padding: [u32; 3],
}

#[derive(Debug)]
struct Shelf {
    y: u32,
    height: u32,
    x: u32,
}

#[derive(Debug, Default)]
pub(crate) struct ShelfAllocator {
    shelves: Vec<Shelf>,
    next_y: u32,
}

#[derive(Debug, Default)]
pub struct GlyphAtlas {
    slots: HashMap<AtlasKey, Slot, BuildHasherDefault<KeyHasher>>,
    shelves: ShelfAllocator,
    jobs: Vec<RasterJob>,
    reset_pending: bool,
}

impl AtlasKey {
    pub fn new(band_offset: u32, origin: [f32; 2], size: [f32; 2]) -> Option<Self> {
        let [width, height] = size;

        if band_offset >= MAX_BAND_OFFSET
            || width < MIN_BOX_SIZE
            || height < MIN_BOX_SIZE
            || width >= MAX_BOX_SIZE
            || height >= MAX_BOX_SIZE
        {
            return None;
        }

        Some(Self(
            u64::from(band_offset) << 38
                | (round_steps(width, SIZE_STEPS) as u64) << 22
                | (round_steps(height, SIZE_STEPS) as u64) << 6
                | phase(origin[0]) << 2
                | phase(origin[1]),
        ))
    }

    fn band_offset(self) -> u32 {
        (self.0 >> 38) as u32
    }

    fn size_steps(self) -> [f32; 2] {
        [
            ((self.0 >> 22) & SIZE_MASK) as f32,
            ((self.0 >> 6) & SIZE_MASK) as f32,
        ]
    }

    fn phase_steps(self) -> [f32; 2] {
        [
            ((self.0 >> 2) & PHASE_MASK) as f32,
            (self.0 & PHASE_MASK) as f32,
        ]
    }
}

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }

    fn write_u64(&mut self, value: u64) {
        const MULTIPLIER: u64 = 0x9E37_79B9_7F4A_7C15;

        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(MULTIPLIER);
    }
}

impl ShelfAllocator {
    pub(crate) fn allocate(&mut self, width: u32, height: u32, size: u32) -> Option<[u32; 2]> {
        if let Some(shelf) = self.shelves.iter_mut().find(|shelf| {
            height <= shelf.height && height * 4 >= shelf.height * 3 && shelf.x + width <= size
        }) {
            let position = [shelf.x, shelf.y];

            shelf.x += width;

            return Some(position);
        }

        if self.next_y + height > size || width > size {
            return None;
        }

        let y = self.next_y;

        self.shelves.push(Shelf {
            y,
            height,
            x: width,
        });
        self.next_y += height;

        Some([0, y])
    }

    pub(crate) fn clear(&mut self) {
        self.shelves.clear();
        self.next_y = 0;
    }
}

impl GlyphAtlas {
    pub fn begin_frame(&mut self) {
        if !self.reset_pending {
            return;
        }

        self.slots.clear();
        self.shelves.clear();
        self.jobs.clear();
        self.reset_pending = false;
    }

    pub fn lookup(&mut self, key: AtlasKey, bounds: [f32; 4]) -> Option<Slot> {
        if self.reset_pending {
            return None;
        }

        if let Some(slot) = self.slots.get(&key) {
            return Some(*slot);
        }

        let [width, height] = key.size_steps().map(|steps| steps / SIZE_STEPS);
        let [offset_x, offset_y] = key.phase_steps().map(|steps| steps / PHASE_STEPS);

        let start_x = (offset_x + bounds[0] * width - MARGIN).floor() as i32;
        let start_y = (offset_y + bounds[1] * height - MARGIN).floor() as i32;
        let end_x = (offset_x + bounds[2] * width + MARGIN).ceil() as i32;
        let end_y = (offset_y + bounds[3] * height + MARGIN).ceil() as i32;

        let slot_width = end_x - start_x;
        let slot_height = end_y - start_y;

        if slot_width <= 0 || slot_height <= 0 || slot_width > MAX_SLOT || slot_height > MAX_SLOT {
            return None;
        }

        let Some([x, y]) = self.shelves.allocate(
            slot_width as u32 + GAP,
            slot_height as u32 + GAP,
            ATLAS_SIZE,
        ) else {
            self.reset_pending = true;

            return None;
        };

        let atlas = ATLAS_SIZE as f32;
        let rect = [
            (start_x as f32 - offset_x) / width,
            (start_y as f32 - offset_y) / height,
            (end_x as f32 - offset_x) / width,
            (end_y as f32 - offset_y) / height,
        ];

        let slot = Slot {
            uv: [
                x as f32 / atlas,
                y as f32 / atlas,
                (x as i32 + slot_width) as f32 / atlas,
                (y as i32 + slot_height) as f32 / atlas,
            ],
            rect,
        };

        self.slots.insert(key, slot);
        self.jobs.push(RasterJob {
            region: rect,
            slot: [x as f32, y as f32, slot_width as f32, slot_height as f32],
            band_offset: key.band_offset(),
            padding: [0; 3],
        });

        Some(slot)
    }

    pub fn take_jobs(&mut self) -> Vec<RasterJob> {
        std::mem::take(&mut self.jobs)
    }

    pub fn reset_pending(&self) -> bool {
        self.reset_pending
    }

    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }
}

pub fn snap_position(position: f32) -> f32 {
    round_steps(position, PHASE_STEPS) as f32 / PHASE_STEPS
}

pub fn snap_size(size: f32) -> f32 {
    round_steps(size, SIZE_STEPS) as f32 / SIZE_STEPS
}

fn round_steps(value: f32, steps: f32) -> i64 {
    (value * steps + 0.5).floor() as i64
}

fn phase(position: f32) -> u64 {
    round_steps(position, PHASE_STEPS) as u64 & PHASE_MASK
}
