use std::sync::Arc;

use neon_ui_render::{DITHER_FLAG, FontMetrics, Image, Primitive, PrimitiveKind};

use crate::{
    color::Color,
    context::Context,
    font::{FontId, Shaped, Weight},
    geometry::{Pos2, Rect, Vec2, pos2, vec2},
};

const MIN_ALPHA: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Min,
    Center,
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Align2 {
    pub horizontal: Align,
    pub vertical: Align,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radii(pub [f32; 4]);

#[derive(Clone, Copy, Debug)]
pub struct RectStyle {
    pub radii: Radii,
    pub fill: Color,
    pub gradient_end: Option<(Color, Vec2)>,
    pub outline: Option<(Color, f32)>,
    pub shadow: Option<(Color, f32)>,
    pub shadow_offset: Vec2,
    pub dither: bool,
}

pub struct Painter<'a> {
    pub(crate) context: &'a mut Context,
    pub(crate) layer: usize,
    pub(crate) clip: Rect,
    pub(crate) soft_mask: [f32; 4],
    pub(crate) opacity: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Slot(usize);

impl Align2 {
    pub const LEFT_TOP: Self = Self::new(Align::Min, Align::Min);
    pub const LEFT_CENTER: Self = Self::new(Align::Min, Align::Center);
    pub const CENTER_TOP: Self = Self::new(Align::Center, Align::Min);
    pub const CENTER_CENTER: Self = Self::new(Align::Center, Align::Center);
    pub const RIGHT_TOP: Self = Self::new(Align::Max, Align::Min);
    pub const RIGHT_CENTER: Self = Self::new(Align::Max, Align::Center);

    pub const fn new(horizontal: Align, vertical: Align) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }

    fn top_left(self, anchor: Pos2, size: Vec2) -> Pos2 {
        let offset = |align: Align, length: f32| match align {
            Align::Min => 0.0,
            Align::Center => -length * 0.5,
            Align::Max => -length,
        };

        pos2(
            anchor.x + offset(self.horizontal, size.x),
            anchor.y + offset(self.vertical, size.y),
        )
    }
}

impl From<f32> for Radii {
    fn from(radius: f32) -> Self {
        Self([radius; 4])
    }
}

impl From<[f32; 4]> for Radii {
    fn from(radii: [f32; 4]) -> Self {
        Self(radii)
    }
}

impl RectStyle {
    pub fn filled(fill: Color, radii: impl Into<Radii>) -> Self {
        Self {
            radii: radii.into(),
            fill,
            gradient_end: None,
            outline: None,
            shadow: None,
            shadow_offset: vec2(0.0, 0.0),
            dither: false,
        }
    }

    pub fn gradient(mut self, end: Color, direction: Vec2) -> Self {
        self.gradient_end = Some((end, direction));
        self
    }

    pub fn outlined(mut self, color: Color, width: f32) -> Self {
        self.outline = Some((color, width));
        self
    }

    pub fn shadowed(mut self, color: Color, radius: f32) -> Self {
        self.shadow = Some((color, radius));
        self
    }

    pub fn shadow_offset(mut self, offset: Vec2) -> Self {
        self.shadow_offset = offset;
        self
    }
}

impl<'a> Painter<'a> {
    pub fn with_clip_rect(self, clip: Rect) -> Self {
        Self {
            clip: self.clip.intersect(clip),
            ..self
        }
    }

    pub fn clip_rect(&self) -> Rect {
        self.clip
    }

    pub fn set_clip_rect(&mut self, clip: Rect) {
        self.clip = clip;
    }

    pub fn rect_filled(&mut self, rect: Rect, radii: impl Into<Radii>, color: Color) {
        self.rect(rect, &RectStyle::filled(color, radii));
    }

    pub fn rect_stroke(&mut self, rect: Rect, radii: impl Into<Radii>, width: f32, color: Color) {
        self.rect(
            rect,
            &RectStyle::filled(Color::TRANSPARENT, radii).outlined(color, width),
        );
    }

    pub fn rect_shadow(&mut self, rect: Rect, radii: impl Into<Radii>, radius: f32, color: Color) {
        self.rect(
            rect,
            &RectStyle::filled(Color::TRANSPARENT, radii).shadowed(color, radius),
        );
    }

    pub fn rect(&mut self, rect: Rect, style: &RectStyle) {
        if let Some(primitive) = self.rect_primitive(rect, style) {
            self.push(primitive);
        }
    }

    pub fn reserve(&mut self) -> Slot {
        let mut placeholder = Primitive::new(PrimitiveKind::Rectangle, [0.0; 4], 0);

        placeholder.clip = [0.0; 4];

        Slot(self.context.push_primitive(self.layer, placeholder))
    }

    pub fn fill_slot(&mut self, slot: Slot, rect: Rect, style: &RectStyle) {
        if let Some(mut primitive) = self.rect_primitive(rect, style) {
            primitive.clip = self.clip.as_array();
            primitive.soft_mask = self.soft_mask;

            self.context
                .replace_primitive(self.layer, slot.0, primitive);
        }
    }

    pub fn circle_filled(&mut self, center: Pos2, radius: f32, color: Color) {
        self.circle(center, radius, color, None);
    }

    pub fn circle_stroke(&mut self, center: Pos2, radius: f32, width: f32, color: Color) {
        self.circle(center, radius, Color::TRANSPARENT, Some((color, width)));
    }

    pub fn fillet(&mut self, rect: Rect, center_corner: Corner, color: Color) {
        let color = self.faded(color);

        if color.alpha() < MIN_ALPHA || !rect.is_positive() || !self.visible(rect) {
            return;
        }

        let mut primitive = Primitive::new(
            PrimitiveKind::Fillet,
            [rect.left(), rect.top(), rect.width(), rect.height()],
            color.packed(),
        );

        primitive.extra = [center_corner as u32 as f32, 0.0, 0.0, 0.0];

        self.push(primitive);
    }

    pub fn triangle(&mut self, center: Pos2, size: Vec2, rotation: f32, color: Color) {
        let rect = Rect::from_center_size(center, size);
        let mut primitive = Primitive::new(
            PrimitiveKind::Triangle,
            [rect.left(), rect.top(), size.x, size.y],
            self.faded(color).packed(),
        );

        primitive.rotation = rotation;

        if self.visible(rect.expand(size.x.max(size.y))) && primitive.fill >> 24 >= MIN_ALPHA.into()
        {
            self.push(primitive);
        }
    }

    pub fn text(
        &mut self,
        anchor: Pos2,
        align: Align2,
        text: &str,
        font: FontId,
        color: Color,
    ) -> Rect {
        let shaped = self.context.fonts.shape(text, font.weight);
        let size = vec2(
            shaped.width * font.size,
            self.context.fonts.line_height(font),
        );
        let top_left = align.top_left(anchor, size);

        let rect = Rect::from_min_size(top_left, size);
        let color = self.faded(color);

        if color.alpha() < MIN_ALPHA || !self.visible(rect.expand(font.size)) {
            return rect;
        }

        let baseline = (top_left.y + self.context.fonts.ascender(font)).round();
        let packed = color.packed();

        for glyph in shaped.glyphs.iter().filter(|glyph| glyph.visible) {
            let [left, top, right, bottom] = glyph.bounds;

            let glyph_rect = [
                top_left.x + (glyph.x + left) * font.size,
                baseline + top * font.size,
                (right - left) * font.size,
                (bottom - top) * font.size,
            ];
            let bounds = Rect::from_min_size(
                pos2(glyph_rect[0], glyph_rect[1]),
                vec2(glyph_rect[2], glyph_rect[3]),
            );

            if !self.clip.intersects(bounds) {
                continue;
            }

            let mut primitive = Primitive::glyph(glyph_rect, packed, glyph.band_offset);

            primitive.clip = self.clip.as_array();
            primitive.soft_mask = self.soft_mask;

            self.context.push_primitive(self.layer, primitive);
        }

        rect
    }

    pub fn primitive(&mut self, primitive: Primitive) {
        self.push(primitive);
    }

    pub fn push_raw(&mut self, primitive: Primitive) {
        self.context.push_primitive(self.layer, primitive);
    }

    pub fn shapes(&mut self, rects: &[[f32; 4]]) -> u32 {
        self.context.push_shapes(rects)
    }

    pub fn image(&mut self, image: &Image) -> u32 {
        self.context.push_image(image)
    }

    pub fn shape_text(&mut self, text: &str, weight: Weight) -> Arc<Shaped> {
        self.context.fonts.shape(text, weight)
    }

    pub fn font_metrics(&self, weight: Weight) -> FontMetrics {
        self.context.fonts.metrics(weight)
    }

    pub fn measure(&mut self, text: &str, font: FontId) -> Vec2 {
        self.context.fonts.measure(text, font)
    }

    fn circle(&mut self, center: Pos2, radius: f32, fill: Color, outline: Option<(Color, f32)>) {
        let rect = Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0));
        let mut primitive = Primitive::new(
            PrimitiveKind::Circle,
            [rect.left(), rect.top(), rect.width(), rect.height()],
            self.faded(fill).packed(),
        );

        primitive.extra = [1.0, 0.0, 0.0, 0.0];

        if let Some((color, width)) = outline {
            primitive.outline = self.faded(color).packed();
            primitive.outline_width = width;
        }

        if radius > 0.0 && self.visible(rect) {
            self.push(primitive);
        }
    }

    fn rect_primitive(&self, rect: Rect, style: &RectStyle) -> Option<Primitive> {
        if !rect.is_positive() {
            return None;
        }

        let fill = self.faded(style.fill);
        let outline = style
            .outline
            .map(|(color, width)| (self.faded(color), width));
        let shadow = style
            .shadow
            .map(|(color, radius)| (self.faded(color), radius));

        let invisible = fill.alpha() < MIN_ALPHA
            && style.gradient_end.is_none()
            && outline.is_none_or(|(color, _)| color.alpha() < MIN_ALPHA)
            && shadow.is_none_or(|(color, _)| color.alpha() < MIN_ALPHA);
        let reach = shadow.map_or(0.0, |(_, radius)| radius * 2.0)
            + style.shadow_offset.x.abs().max(style.shadow_offset.y.abs());

        if invisible || !self.visible(rect.expand(reach)) {
            return None;
        }

        let mut primitive = Primitive::new(
            PrimitiveKind::Rectangle,
            [rect.left(), rect.top(), rect.width(), rect.height()],
            fill.packed(),
        );

        primitive.radii = style.radii.0;

        if let Some((end, direction)) = style.gradient_end {
            primitive.fill_end = self.faded(end).packed();
            primitive.extra = [direction.x, direction.y, 0.0, 0.0];
        }

        if let Some((color, width)) = outline {
            primitive.outline = color.packed();
            primitive.outline_width = width;
        }

        if let Some((color, radius)) = shadow {
            primitive.shadow_color = color.packed();
            primitive.shadow_radius = radius;
            primitive.extra[2] = style.shadow_offset.x;
            primitive.extra[3] = style.shadow_offset.y;
        }

        if style.dither {
            primitive.kind |= DITHER_FLAG;
        }

        Some(primitive)
    }

    fn faded(&self, color: Color) -> Color {
        if self.opacity >= 1.0 {
            color
        } else {
            color.gamma_multiply(self.opacity)
        }
    }

    fn visible(&self, bounds: Rect) -> bool {
        self.clip.intersects(bounds)
    }

    fn push(&mut self, mut primitive: Primitive) {
        primitive.clip = self.clip.as_array();
        primitive.soft_mask = self.soft_mask;

        self.context.push_primitive(self.layer, primitive);
    }
}
