use std::{cell::Cell, collections::HashMap};

use ttf_parser::{Face, FaceParsingError, GlyphId, OutlineBuilder};

const MAX_BANDS: usize = 16;
const CURVES_PER_BAND: usize = 3;
const BAND_MARGIN: f32 = 0.25;
const FLAT_CURVE_HEIGHT: f32 = 1e-7;
const CUBIC_TOLERANCE: f32 = 1e-3;
const MAX_CUBIC_DEPTH: u32 = 8;
const MIN_PADDING: f32 = 0.06;
const MIN_PADDING_UNITS: f32 = 32.0;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct FontIndex(usize);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphInfo {
    pub band_offset: u32,
    pub bounds: [f32; 4],
    pub advance: f32,
    pub bearing: [f32; 2],
    pub size: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    pub ascender: f32,
    pub descender: f32,
    pub line_gap: f32,
    pub underline: f32,
}

#[derive(Debug)]
pub enum GlyphError {
    InvalidFont(FaceParsingError),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    pub points: [[f32; 2]; 3],
    pub min_y: f32,
    pub max_y: f32,
}

#[derive(Default)]
pub struct GlyphStore {
    fonts: Vec<Face<'static>>,
    cache: HashMap<(FontIndex, u16), GlyphInfo>,
    curves: Vec<[u32; 4]>,
    bands: Vec<u32>,
    dirty: Cell<bool>,
}

struct QuadBuilder {
    scale: f32,
    start: [f32; 2],
    current: [f32; 2],
    quads: Vec<[[f32; 2]; 3]>,
}

impl std::fmt::Display for GlyphError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidFont(error) => write!(formatter, "invalid font: {error}"),
        }
    }
}

impl std::error::Error for GlyphError {}

impl Curve {
    pub fn new(points: [[f32; 2]; 3]) -> Self {
        let ys = points.map(|point| point[1]);

        Self {
            points,
            min_y: ys[0].min(ys[1]).min(ys[2]),
            max_y: ys[0].max(ys[1]).max(ys[2]),
        }
    }

    fn min_x(&self) -> f32 {
        self.points[0][0]
            .min(self.points[1][0])
            .min(self.points[2][0])
    }

    fn max_x(&self) -> f32 {
        self.points[0][0]
            .max(self.points[1][0])
            .max(self.points[2][0])
    }
}

impl GlyphStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_font(&mut self, bytes: &'static [u8]) -> Result<FontIndex, GlyphError> {
        let face = Face::parse(bytes, 0).map_err(GlyphError::InvalidFont)?;

        self.fonts.push(face);

        Ok(FontIndex(self.fonts.len() - 1))
    }

    pub fn glyph(&mut self, font: FontIndex, character: char) -> GlyphInfo {
        let id = self.fonts[font.0]
            .glyph_index(character)
            .unwrap_or(GlyphId(0));

        if let Some(info) = self.cache.get(&(font, id.0)) {
            return *info;
        }

        let info = self.build_glyph(font, id);

        self.cache.insert((font, id.0), info);
        self.dirty.set(true);

        info
    }

    pub fn ascender(&self, font: FontIndex) -> f32 {
        let face = &self.fonts[font.0];

        f32::from(face.ascender()) / f32::from(face.units_per_em())
    }

    pub fn descender(&self, font: FontIndex) -> f32 {
        let face = &self.fonts[font.0];

        f32::from(face.descender()) / f32::from(face.units_per_em())
    }

    pub fn add_outline(&mut self, outline: &[[[f32; 2]; 4]]) -> GlyphInfo {
        let mut builder = QuadBuilder::new(1.0);

        for &[start, control_a, control_b, end] in outline {
            builder.current = start;
            builder.push_cubic([start, control_a, control_b, end], 0);
        }

        let curves: Vec<Curve> = builder.quads.iter().copied().map(Curve::new).collect();
        let curve_start = self.curves.len() as u32;

        self.curves.extend(curves.iter().map(pack_curve));

        let band_offset = append_bands(&mut self.bands, &mut self.curves, &curves, curve_start);

        self.dirty.set(true);

        GlyphInfo {
            band_offset,
            bounds: [0.0, 0.0, 1.0, 1.0],
            advance: 1.0,
            bearing: [0.0; 2],
            size: [1.0; 2],
        }
    }

    pub fn metrics(&self, font: FontIndex) -> FontMetrics {
        const FALLBACK_UNDERLINE: f32 = 0.05;

        let face = &self.fonts[font.0];
        let units = f32::from(face.units_per_em());
        let hhea = face.tables().hhea;

        let underline = face
            .underline_metrics()
            .map_or((units * FALLBACK_UNDERLINE).round(), |metrics| {
                f32::from(metrics.thickness)
            });

        FontMetrics {
            ascender: f32::from(hhea.ascender) / units,
            descender: f32::from(hhea.descender) / units,
            line_gap: f32::from(hhea.line_gap) / units,
            underline: underline / units,
        }
    }

    pub fn dirty(&self) -> bool {
        self.dirty.get()
    }

    pub fn mark_uploaded(&self) {
        self.dirty.set(false);
    }

    pub(crate) fn curves(&self) -> &[[u32; 4]] {
        &self.curves
    }

    pub(crate) fn bands(&self) -> &[u32] {
        &self.bands
    }

    fn build_glyph(&mut self, font: FontIndex, id: GlyphId) -> GlyphInfo {
        let face = &self.fonts[font.0];
        let scale = 1.0 / f32::from(face.units_per_em());

        let advance = face
            .glyph_hor_advance(id)
            .map_or(0.0, |value| f32::from(value) * scale);

        let mut builder = QuadBuilder::new(scale);

        let outline = face.outline_glyph(id, &mut builder);

        let Some(rect) = outline.filter(|_| !builder.quads.is_empty()) else {
            let band_offset = append_bands(&mut self.bands, &mut self.curves, &[], 0);

            return GlyphInfo {
                band_offset,
                bounds: [0.0; 4],
                advance,
                bearing: [0.0; 2],
                size: [0.0; 2],
            };
        };

        let padding = MIN_PADDING.max(MIN_PADDING_UNITS * scale);
        let x_min = f32::from(rect.x_min) * scale - padding;
        let x_max = f32::from(rect.x_max) * scale + padding;
        let y_min = f32::from(rect.y_min) * scale - padding;
        let y_max = f32::from(rect.y_max) * scale + padding;

        let width = x_max - x_min;
        let height = y_max - y_min;

        let curves: Vec<Curve> = builder
            .quads
            .iter()
            .map(|quad| Curve::new(quad.map(|[x, y]| [(x - x_min) / width, (y_max - y) / height])))
            .collect();

        let curve_start = self.curves.len() as u32;

        self.curves.extend(curves.iter().map(pack_curve));

        let band_offset = append_bands(&mut self.bands, &mut self.curves, &curves, curve_start);

        GlyphInfo {
            band_offset,
            bounds: [x_min, -y_max, x_max, -y_min],
            advance,
            bearing: [x_min, -y_max],
            size: [width, height],
        }
    }
}

impl QuadBuilder {
    fn new(scale: f32) -> Self {
        Self {
            scale,
            start: [0.0; 2],
            current: [0.0; 2],
            quads: Vec::new(),
        }
    }

    fn scaled(&self, x: f32, y: f32) -> [f32; 2] {
        [x * self.scale, y * self.scale]
    }

    fn push_cubic(&mut self, cubic: [[f32; 2]; 4], depth: u32) {
        let [p0, p1, p2, p3] = cubic;

        let deviation = [
            p3[0] - 3.0 * p2[0] + 3.0 * p1[0] - p0[0],
            p3[1] - 3.0 * p2[1] + 3.0 * p1[1] - p0[1],
        ];
        let error = deviation[0].hypot(deviation[1]) * (3f32.sqrt() / 36.0);

        if error <= CUBIC_TOLERANCE || depth >= MAX_CUBIC_DEPTH {
            let control = [
                (3.0 * (p1[0] + p2[0]) - (p0[0] + p3[0])) * 0.25,
                (3.0 * (p1[1] + p2[1]) - (p0[1] + p3[1])) * 0.25,
            ];

            self.quads.push([p0, control, p3]);

            return;
        }

        let mid = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let p01 = mid(p0, p1);
        let p12 = mid(p1, p2);
        let p23 = mid(p2, p3);

        let p012 = mid(p01, p12);
        let p123 = mid(p12, p23);

        let split = mid(p012, p123);

        self.push_cubic([p0, p01, p012, split], depth + 1);
        self.push_cubic([split, p123, p23, p3], depth + 1);
    }
}

impl OutlineBuilder for QuadBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.scaled(x, y);
        self.current = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let end = self.scaled(x, y);
        let middle = [
            (self.current[0] + end[0]) * 0.5,
            (self.current[1] + end[1]) * 0.5,
        ];

        self.quads.push([self.current, middle, end]);
        self.current = end;
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let control = self.scaled(x1, y1);
        let end = self.scaled(x, y);

        self.quads.push([self.current, control, end]);
        self.current = end;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let cubic = [
            self.current,
            self.scaled(x1, y1),
            self.scaled(x2, y2),
            self.scaled(x, y),
        ];

        self.push_cubic(cubic, 0);
        self.current = cubic[3];
    }

    fn close(&mut self) {
        if self.current != self.start {
            self.line_to(self.start[0] / self.scale, self.start[1] / self.scale);
        }
    }
}

pub fn append_bands(
    data: &mut Vec<u32>,
    band_curves: &mut Vec<[u32; 4]>,
    curves: &[Curve],
    curve_start: u32,
) -> u32 {
    let header = data.len() as u32;
    let band_count = (curves.len() / CURVES_PER_BAND).clamp(1, MAX_BANDS);

    data.extend([band_count as u32, curve_start, curves.len() as u32]);

    let entries = data.len();

    data.resize(entries + band_count * 3, 0);

    let band_height = 1.0 / band_count as f32;
    let margin = band_height * BAND_MARGIN;

    for band in 0..band_count {
        let low = band as f32 * band_height - margin;
        let high = (band + 1) as f32 * band_height + margin;

        let mut members: Vec<usize> = (0..curves.len())
            .filter(|&index| {
                let curve = &curves[index];

                curve.max_y - curve.min_y > FLAT_CURVE_HEIGHT
                    && curve.max_y >= low
                    && curve.min_y <= high
            })
            .collect();

        let left = members
            .iter()
            .map(|&index| curves[index].min_x())
            .fold(f32::INFINITY, f32::min);
        let right = members
            .iter()
            .map(|&index| curves[index].max_x())
            .fold(f32::NEG_INFINITY, f32::max);

        let split = if members.is_empty() {
            0.5
        } else {
            (left + right) * 0.5
        };

        let entry = entries + band * 3;

        data[entry] = band_curves.len() as u32;
        data[entry + 1] = members.len() as u32;
        data[entry + 2] = split.to_bits();

        members.sort_by(|&a, &b| curves[b].max_x().total_cmp(&curves[a].max_x()));
        band_curves.extend(members.iter().map(|&index| pack_curve(&curves[index])));

        members.sort_by(|&a, &b| curves[a].min_x().total_cmp(&curves[b].min_x()));
        band_curves.extend(members.iter().map(|&index| pack_curve(&curves[index])));
    }

    header
}

pub fn pack_half2(first: f32, second: f32) -> u32 {
    u32::from(f32_to_half(first)) | (u32::from(f32_to_half(second)) << 16)
}

fn pack_curve(curve: &Curve) -> [u32; 4] {
    let [p0, p1, p2] = curve.points;

    [
        pack_half2(p0[0], p0[1]),
        pack_half2(p1[0], p1[1]),
        pack_half2(p2[0], p2[1]),
        pack_half2(curve.min_y, curve.max_y),
    ]
}

fn f32_to_half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xFF) as i32;
    let mantissa = bits & 0x007F_FFFF;

    if exponent == 0xFF {
        return sign | 0x7C00 | if mantissa != 0 { 0x0200 } else { 0 };
    }

    let rebased = exponent - 127 + 15;

    if rebased >= 31 {
        return sign | 0x7C00;
    }

    if rebased <= 0 {
        if rebased < -10 {
            return sign;
        }

        let full = mantissa | 0x0080_0000;
        let shift = (14 - rebased) as u32;

        let mut half = full >> shift;
        let remainder = full & ((1 << shift) - 1);
        let halfway = 1 << (shift - 1);

        if remainder > halfway || (remainder == halfway && half & 1 == 1) {
            half += 1;
        }

        return sign | half as u16;
    }

    let mut half = ((rebased as u32) << 10) | (mantissa >> 13);
    let remainder = mantissa & 0x1FFF;

    if remainder > 0x1000 || (remainder == 0x1000 && half & 1 == 1) {
        half += 1;
    }

    sign | half as u16
}
