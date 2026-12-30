use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    sync::Arc,
};

use neon_ui_render::{FontIndex, FontMetrics, GlyphError, GlyphStore};

use crate::geometry::{Vec2, vec2};

const SHAPING_CACHE_CAPACITY: usize = 2048;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Semibold,
    Face(Face),
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Face(FontIndex);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontId {
    pub size: f32,
    pub weight: Weight,
}

#[derive(Debug)]
pub enum FontError {
    InvalidFont { weight: Weight, source: GlyphError },
    InvalidFace { source: GlyphError },
}

pub struct ShapedGlyph {
    pub x: f32,
    pub band_offset: u32,
    pub bounds: [f32; 4],
    pub visible: bool,
}

pub struct Shaped {
    pub glyphs: Vec<ShapedGlyph>,
    pub width: f32,
}

pub struct FontSet {
    store: GlyphStore,
    regular: FontIndex,
    semibold: FontIndex,
    cache: HashMap<u64, Arc<Shaped>>,
}

impl FontId {
    pub const fn regular(size: f32) -> Self {
        Self {
            size,
            weight: Weight::Regular,
        }
    }

    pub const fn semibold(size: f32) -> Self {
        Self {
            size,
            weight: Weight::Semibold,
        }
    }
}

impl std::fmt::Display for FontError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidFont { weight, source } => {
                write!(formatter, "invalid {weight:?} font: {source}")
            }

            Self::InvalidFace { source } => write!(formatter, "invalid font face: {source}"),
        }
    }
}

impl std::error::Error for FontError {}

impl FontSet {
    pub fn new(regular: &'static [u8], semibold: &'static [u8]) -> Result<Self, FontError> {
        let mut store = GlyphStore::new();

        let regular = store
            .add_font(regular)
            .map_err(|source| FontError::InvalidFont {
                weight: Weight::Regular,
                source,
            })?;
        let semibold = store
            .add_font(semibold)
            .map_err(|source| FontError::InvalidFont {
                weight: Weight::Semibold,
                source,
            })?;

        Ok(Self {
            store,
            regular,
            semibold,
            cache: HashMap::new(),
        })
    }

    pub fn add_face(&mut self, bytes: &'static [u8]) -> Result<Face, FontError> {
        self.store
            .add_font(bytes)
            .map(Face)
            .map_err(|source| FontError::InvalidFace { source })
    }

    pub fn add_outline(&mut self, outline: &[[[f32; 2]; 4]]) -> u32 {
        self.store.add_outline(outline).band_offset
    }

    pub fn metrics(&self, weight: Weight) -> FontMetrics {
        self.store.metrics(self.index(weight))
    }

    pub fn store(&self) -> &GlyphStore {
        &self.store
    }

    pub fn shape(&mut self, text: &str, weight: Weight) -> Arc<Shaped> {
        let key = cache_key(text, weight);

        if let Some(shaped) = self.cache.get(&key) {
            return shaped.clone();
        }

        if self.cache.len() >= SHAPING_CACHE_CAPACITY {
            self.cache.clear();
        }

        let font = self.index(weight);
        let mut glyphs = Vec::with_capacity(text.len());
        let mut x = 0.0;

        for character in text.chars().filter(|character| !character.is_control()) {
            let info = self.store.glyph(font, character);

            glyphs.push(ShapedGlyph {
                x,
                band_offset: info.band_offset,
                bounds: info.bounds,
                visible: info.size[0] > 0.0 && info.size[1] > 0.0,
            });

            x += info.advance;
        }

        let shaped = Arc::new(Shaped { glyphs, width: x });

        self.cache.insert(key, shaped.clone());

        shaped
    }

    pub fn ascender(&self, font: FontId) -> f32 {
        self.store.ascender(self.index(font.weight)) * font.size
    }

    pub fn line_height(&self, font: FontId) -> f32 {
        let index = self.index(font.weight);

        (self.store.ascender(index) - self.store.descender(index)) * font.size
    }

    pub fn measure(&mut self, text: &str, font: FontId) -> Vec2 {
        let width = self.shape(text, font.weight).width * font.size;

        vec2(width, self.line_height(font))
    }

    fn index(&self, weight: Weight) -> FontIndex {
        match weight {
            Weight::Regular => self.regular,
            Weight::Semibold => self.semibold,
            Weight::Face(face) => face.0,
        }
    }
}

fn cache_key(text: &str, weight: Weight) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    text.hash(&mut hasher);
    weight.hash(&mut hasher);

    hasher.finish()
}
