use neon_ui::{Color, Image, Painter};
use neon_ui_render::{BLUR_BREAK_FLAG, BLUR_SHIFT, Gradient, Primitive, PrimitiveKind};

use crate::ui::{
    color::Rgba,
    font::{FontFace, logo},
    theme,
};

const MIN_ALPHA: u8 = 1;
const LAYERS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Screen,
    Horizontal,
    Vertical,
    Hue,
}

#[derive(Clone, Copy, Debug)]
pub struct Fill {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radii: [f32; 4],
    color: Color,
    gradient: Option<Color>,
    paint: Paint,
    outline: Option<(Color, f32)>,
    shadow: Option<(f32, Color, Color)>,
    persistent_shadow: bool,
    blur: f32,
    circle: bool,
}

#[derive(Clone, Debug)]
pub struct Text<'s> {
    text: &'s str,
    x: f32,
    y: f32,
    size: f32,
    face: FontFace,
    color: Color,
    gradient: Option<Color>,
    shadow: bool,
    align: Align,
    rotation: Option<(f32, f32, f32)>,
    plain: bool,
}

#[derive(Clone, Copy, Debug)]
struct Transform {
    scale: f32,
    offset: [f32; 2],
}

struct Run {
    text: String,
    color: Option<Color>,
    bold: bool,
}

pub struct Canvas<'a> {
    painter: Painter<'a>,
    layers: [Vec<Primitive>; LAYERS],
    layer: usize,
    base: Transform,
    transform: Transform,
    opacity: f32,
    clip: [f32; 4],
    classic: bool,
    pub size: [f32; 2],
}

pub struct Merged<'a> {
    pub rects: &'a [[f32; 4]],
    pub radius: f32,
    pub smoothing: f32,
    pub color: Color,
    pub gradient: Option<Color>,
    pub shadow: Option<(f32, Color, Color)>,
    pub blur: bool,
}

impl Fill {
    pub fn rect(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
            radii: [0.0; 4],
            color: Color::TRANSPARENT,
            gradient: None,
            paint: Paint::Screen,
            outline: None,
            shadow: None,
            persistent_shadow: false,
            blur: 0.0,
            circle: false,
        }
    }

    pub fn circle(center_x: f32, center_y: f32, radius: f32) -> Self {
        Self {
            circle: true,
            ..Self::rect(
                center_x - radius,
                center_y - radius,
                radius * 2.0,
                radius * 2.0,
            )
        }
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radii = [radius; 4];
        self
    }

    pub fn radii(
        mut self,
        top_left: f32,
        top_right: f32,
        bottom_right: f32,
        bottom_left: f32,
    ) -> Self {
        self.radii = [top_left, top_right, bottom_right, bottom_left];
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn gradient(mut self, color: impl Into<Option<Color>>) -> Self {
        self.gradient = color.into();
        self
    }

    pub fn paint(mut self, paint: Paint) -> Self {
        self.paint = paint;
        self
    }

    pub fn outline(mut self, color: Color, width: f32) -> Self {
        self.outline = Some((color, width));
        self
    }

    pub fn shadow(mut self, radius: f32, color: Color) -> Self {
        self.shadow = Some((radius, color, color));
        self
    }

    pub fn persistent_shadow(mut self, radius: f32, color: Color) -> Self {
        self.shadow = Some((radius, color, color));
        self.persistent_shadow = true;
        self
    }

    pub fn blur(mut self, enabled: bool) -> Self {
        self.blur = if enabled { 1.0 } else { 0.0 };
        self
    }

    pub fn blur_alpha(mut self, alpha: f32) -> Self {
        self.blur = alpha.clamp(0.0, 1.0);
        self
    }
}

impl<'s> Text<'s> {
    pub fn new(text: &'s str, x: f32, y: f32, size: f32) -> Self {
        Self {
            text,
            x,
            y,
            size,
            face: FontFace::Medium,
            color: Color::WHITE,
            gradient: None,
            shadow: false,
            align: Align::Left,
            rotation: None,
            plain: false,
        }
    }

    pub fn icon(icon: &'s str, x: f32, y: f32, size: f32) -> Self {
        Self {
            plain: true,
            ..Self::new(icon, x, y, size).face(FontFace::Icons)
        }
    }

    pub fn face(mut self, face: FontFace) -> Self {
        self.face = face;
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn gradient(mut self, color: impl Into<Option<Color>>) -> Self {
        self.gradient = color.into();
        self
    }

    pub fn shadow(mut self) -> Self {
        self.shadow = true;
        self
    }

    pub fn shadow_if(mut self, shadow: bool) -> Self {
        self.shadow = shadow;
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    pub fn rotate(mut self, angle: f32, pivot_x: f32, pivot_y: f32) -> Self {
        self.rotation = Some((angle, pivot_x, pivot_y));
        self
    }
}

impl Transform {
    fn point(self, x: f32, y: f32) -> [f32; 2] {
        [
            x * self.scale + self.offset[0],
            y * self.scale + self.offset[1],
        ]
    }

    fn rect(self, x: f32, y: f32, width: f32, height: f32) -> [f32; 4] {
        let [left, top] = self.point(x, y);

        [left, top, width * self.scale, height * self.scale]
    }
}

impl<'a> Canvas<'a> {
    pub fn new(painter: Painter<'a>, scale: f32, classic: bool) -> Self {
        let screen = painter.clip_rect();
        let base = Transform {
            scale,
            offset: [0.0; 2],
        };

        Self {
            painter,
            layers: Default::default(),
            layer: 0,
            base,
            transform: base,
            opacity: 1.0,
            clip: [screen.min.x, screen.min.y, screen.max.x, screen.max.y],
            classic,
            size: [screen.width() / scale, screen.height() / scale],
        }
    }

    pub fn zoom(&mut self, zoom: f32) {
        let center = [
            self.size[0] * 0.5 * self.base.scale,
            self.size[1] * 0.5 * self.base.scale,
        ];

        self.transform = Transform {
            scale: self.base.scale * zoom,
            offset: [center[0] * (1.0 - zoom), center[1] * (1.0 - zoom)],
        };
    }

    pub fn reset_zoom(&mut self) {
        self.transform = self.base;
    }

    pub fn scaled_around(
        &mut self,
        pivot_x: f32,
        pivot_y: f32,
        scale: f32,
        draw: impl FnOnce(&mut Self),
    ) {
        let previous = self.transform;
        let [px, py] = previous.point(pivot_x, pivot_y);

        self.transform = Transform {
            scale: previous.scale * scale,
            offset: [
                px + (previous.offset[0] - px) * scale,
                py + (previous.offset[1] - py) * scale,
            ],
        };
        draw(self);
        self.transform = previous;
    }

    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.0, 1.0);
    }

    pub fn faded(&mut self, opacity: f32, draw: impl FnOnce(&mut Self)) {
        let previous = self.opacity;

        self.opacity = (previous * opacity).clamp(0.0, 1.0);
        draw(self);
        self.opacity = previous;
    }

    pub fn on_layer(&mut self, layer: usize, draw: impl FnOnce(&mut Self)) {
        let previous = self.layer;
        let previous_clip = self.clip;
        let screen = self.painter.clip_rect();

        self.layer = layer.min(LAYERS - 1);
        self.clip = [screen.min.x, screen.min.y, screen.max.x, screen.max.y];
        draw(self);
        self.layer = previous;
        self.clip = previous_clip;
    }

    pub fn scissor(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        draw: impl FnOnce(&mut Self),
    ) {
        let previous = self.clip;
        let [left, top, width, height] = self.transform.rect(x, y, width, height);

        self.clip = [
            previous[0].max(left),
            previous[1].max(top),
            previous[2].min(left + width),
            previous[3].min(top + height),
        ];
        draw(self);
        self.clip = previous;
    }

    pub fn fill(&mut self, fill: Fill) {
        if fill.width <= 0.0 || fill.height <= 0.0 {
            return;
        }

        let color = self.fade(fill.color);
        let gradient = fill.gradient.map(|gradient| self.fade(gradient));
        let shadow = if fill.persistent_shadow {
            fill.shadow
                .map(|(radius, start, end)| (radius, self.fade(start), self.fade(end)))
        } else if theme::shadow_enabled() {
            let strength = theme::shadow_strength();

            fill.shadow.map(|(radius, start, end)| {
                (
                    radius,
                    self.fade(scale_shadow(start, strength)),
                    self.fade(scale_shadow(end, strength)),
                )
            })
        } else {
            None
        };
        let outline = fill.outline.map(|(color, width)| (self.fade(color), width));

        let visible = color.alpha() >= MIN_ALPHA
            || gradient.is_some_and(|gradient| gradient.alpha() >= MIN_ALPHA)
            || shadow.is_some_and(|(_, start, end)| start.alpha().max(end.alpha()) >= MIN_ALPHA)
            || outline.is_some_and(|(color, _)| color.alpha() >= MIN_ALPHA)
            || fill.blur > 0.0
            || fill.paint == Paint::Hue;

        if !visible {
            return;
        }

        let kind = if fill.circle {
            PrimitiveKind::Circle
        } else {
            PrimitiveKind::Rectangle
        };
        let rect = self.transform.rect(fill.x, fill.y, fill.width, fill.height);

        let mut primitive = Primitive::new(kind, rect, color.packed());

        primitive.radii = fill.radii.map(|radius| radius * self.transform.scale);

        if fill.circle {
            primitive.extra = [1.0, 0.0, 0.0, 0.0];
        }

        self.apply_gradient(&mut primitive, gradient, fill.paint);

        if let Some((color, width)) = outline {
            primitive.outline = color.packed();
            primitive.outline_width = width * self.transform.scale;
        }

        if let Some((radius, start, end)) = shadow {
            primitive.shadow_radius = radius * self.transform.scale;
            primitive.shadow_color = start.packed();
            primitive.shadow_end = end.packed();
        }

        if fill.blur > 0.0 {
            let blur_alpha = ((fill.blur * self.opacity) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u32;

            primitive.kind |= blur_alpha << BLUR_SHIFT;
        }

        self.emit(primitive);
    }

    pub fn image(&mut self, image: &Image, x: f32, y: f32, width: f32, height: f32) {
        self.rounded_image(image, x, y, width, height, 0.0);
    }

    pub fn rounded_image(
        &mut self,
        image: &Image,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radius: f32,
    ) {
        let tint = self.fade(Color::WHITE);

        if width <= 0.0 || height <= 0.0 || tint.alpha() < MIN_ALPHA {
            return;
        }

        let rect = self.transform.rect(x, y, width, height);

        if !self.visible(rect, 0.0) {
            return;
        }

        let index = self.painter.image(image);

        let mut primitive = Primitive::image(rect, tint.packed(), index);

        primitive.radii = [radius * self.transform.scale; 4];
        self.emit(primitive);
    }

    pub fn triangle(
        &mut self,
        center_x: f32,
        center_y: f32,
        size: f32,
        rotation: f32,
        top: Color,
        bottom: Color,
    ) {
        if size <= 0.0 {
            return;
        }

        let top = self.fade(top);
        let bottom = self.fade(bottom);

        if top.alpha().max(bottom.alpha()) < MIN_ALPHA {
            return;
        }

        let rect = self
            .transform
            .rect(center_x - size * 0.5, center_y - size * 0.5, size, size);
        let mut primitive = Primitive::new(PrimitiveKind::Triangle, rect, top.packed());

        primitive.rotation = rotation;
        self.apply_gradient(&mut primitive, Some(bottom), Paint::Vertical);
        self.emit(primitive);
    }

    pub fn merged(&mut self, shape: Merged) {
        let Merged {
            rects,
            radius,
            smoothing,
            color,
            gradient,
            shadow,
            blur,
        } = shape;
        let rects: Vec<[f32; 4]> = rects
            .iter()
            .filter(|rect| rect[2] > 0.0 && rect[3] > 0.0)
            .copied()
            .collect();

        if rects.is_empty() {
            return;
        }

        let left = rects.iter().map(|rect| rect[0]).fold(f32::MAX, f32::min);
        let top = rects.iter().map(|rect| rect[1]).fold(f32::MAX, f32::min);
        let right = rects
            .iter()
            .map(|rect| rect[0] + rect[2])
            .fold(f32::MIN, f32::max);
        let bottom = rects
            .iter()
            .map(|rect| rect[1] + rect[3])
            .fold(f32::MIN, f32::max);
        let scale = self.transform.scale;

        let edges: Vec<[f32; 4]> = rects
            .iter()
            .map(|rect| {
                [
                    (rect[0] - left) * scale,
                    (rect[1] - top) * scale,
                    (rect[0] + rect[2] - left) * scale,
                    (rect[1] + rect[3] - top) * scale,
                ]
            })
            .collect();
        let color = self.fade(color);
        let gradient = gradient.map(|gradient| self.fade(gradient));
        let shadow = if theme::shadow_enabled() {
            let strength = theme::shadow_strength();

            shadow.map(|(radius, start, end)| {
                (
                    radius,
                    self.fade(scale_shadow(start, strength)),
                    self.fade(scale_shadow(end, strength)),
                )
            })
        } else {
            None
        };
        let first = self.painter.shapes(&edges);
        let bounds = self.transform.rect(left, top, right - left, bottom - top);

        let mut primitive = Primitive::new(PrimitiveKind::Merged, bounds, color.packed());

        self.apply_gradient(&mut primitive, gradient, Paint::Screen);

        const SCREEN_EDGE_TOLERANCE: f32 = 0.5;

        primitive.extra = [
            first as f32,
            edges.len() as f32,
            radius * scale,
            smoothing * scale,
        ];

        let [x, y, width, height] = bounds;
        let tolerance = SCREEN_EDGE_TOLERANCE * self.base.scale;
        let [screen_width, screen_height] = self.size.map(|extent| extent * self.base.scale);

        primitive.radii = [
            x <= tolerance,
            y <= tolerance,
            x + width >= screen_width - tolerance,
            y + height >= screen_height - tolerance,
        ]
        .map(|flush| if flush { 1.0 } else { 0.0 });

        if let Some((radius, start, end)) = shadow {
            primitive.shadow_radius = radius * scale;
            primitive.shadow_color = start.packed();
            primitive.shadow_end = end.packed();
        }

        if blur {
            let blur_alpha = (self.opacity * 255.0).round().clamp(0.0, 255.0) as u32;

            primitive.kind |= blur_alpha << BLUR_SHIFT;
        }

        self.emit(primitive);
    }

    pub fn text_width(&mut self, text: &str, face: FontFace, size: f32) -> f32 {
        let weight = face.weight();

        parse_runs(text, false)
            .iter()
            .map(|run| self.painter.shape_text(&run.text, weight).width)
            .sum::<f32>()
            * size
    }

    pub fn text(&mut self, text: Text) -> f32 {
        let weight = text.face.weight();
        let runs = parse_runs(text.text, text.plain);

        let shaped: Vec<_> = runs
            .iter()
            .map(|run| self.painter.shape_text(&run.text, weight))
            .collect();
        let width = shaped.iter().map(|shaped| shaped.width).sum::<f32>() * text.size;

        if width <= 0.0 {
            return 0.0;
        }

        let metrics = self.painter.font_metrics(weight);
        let x = match text.align {
            Align::Left => text.x,
            Align::Center => text.x - width / 2.0,
            Align::Right => text.x - width,
        };
        let baseline =
            text.y + (metrics.ascender + metrics.descender * 0.5 - metrics.underline) * text.size;

        if text.shadow {
            let offset = 2.5 / 32.0 * text.size;

            self.text_layer(&text, &runs, &shaped, [x + offset, baseline + offset], true);
        }

        self.text_layer(&text, &runs, &shaped, [x, baseline], false);

        width
    }

    pub fn logo(&mut self, x: f32, y: f32, size: f32, tint: Option<Color>) {
        for layer in logo() {
            let [left, top, width, height] = self.transform.rect(x, y, size, size);
            let (top_color, bottom_color) = match tint {
                Some(tint) => (tint_rgb(layer.top, tint), tint_rgb(layer.bottom, tint)),
                None => (
                    Color::rgb(layer.top[0], layer.top[1], layer.top[2]),
                    Color::rgb(layer.bottom[0], layer.bottom[1], layer.bottom[2]),
                ),
            };
            let top_color = self.fade(top_color);
            let bottom_color = self.fade(bottom_color);

            if top_color.alpha().max(bottom_color.alpha()) < MIN_ALPHA {
                continue;
            }

            let mut primitive = Primitive::glyph(
                [left, top, width, height],
                top_color.packed(),
                layer.band_offset,
            );

            primitive.fill_end = bottom_color.packed();
            primitive.gradient = Gradient::Span as u32;
            primitive.span = [top + layer.start * height, top + layer.end * height];

            self.emit(primitive);
        }
    }

    pub fn finish(mut self) {
        for (layer_index, mut layer) in std::mem::take(&mut self.layers).into_iter().enumerate() {
            if layer_index > 0
                && layer.iter().any(Primitive::has_blur)
                && let Some(first) = layer.first_mut()
            {
                first.kind |= BLUR_BREAK_FLAG;
            }

            for primitive in layer {
                self.painter.push_raw(primitive);
            }
        }
    }

    fn text_layer(
        &mut self,
        text: &Text,
        runs: &[Run],
        shaped: &[std::sync::Arc<neon_ui::Shaped>],
        [x, baseline]: [f32; 2],
        shadow: bool,
    ) {
        let base = text.color;
        let mut cursor = x;

        for (run, shaped) in runs.iter().zip(shaped) {
            let resolved = match run.color {
                Some(color) => color.with_alpha(color.alpha_i() * base.alpha_i() / 255),
                None => base,
            };
            let (color, gradient) = if shadow {
                (
                    Color::BLACK
                        .with_alpha((resolved.alpha_i() as f32 * (1.0 / 1.4)).round() as i32),
                    None,
                )
            } else if run.color.is_some() {
                (resolved, None)
            } else {
                (resolved, text.gradient)
            };
            let color = self.fade(color);
            let gradient = gradient.map(|gradient| self.fade(gradient));

            if color.alpha() >= MIN_ALPHA
                || gradient.is_some_and(|gradient| gradient.alpha() >= MIN_ALPHA)
            {
                for glyph in shaped.glyphs.iter().filter(|glyph| glyph.visible) {
                    let glyph_x = cursor + glyph.x * text.size;

                    self.glyph(text, glyph, glyph_x, baseline, color, gradient);

                    if run.bold {
                        self.glyph(
                            text,
                            glyph,
                            glyph_x + 0.045 * text.size,
                            baseline,
                            color,
                            gradient,
                        );
                    }
                }
            }

            cursor += shaped.width * text.size;
        }
    }

    fn glyph(
        &mut self,
        text: &Text,
        glyph: &neon_ui::ShapedGlyph,
        x: f32,
        baseline: f32,
        color: Color,
        gradient: Option<Color>,
    ) {
        let [left, top, right, bottom] = glyph.bounds;
        let size = text.size;

        let mut rect = [
            x + left * size,
            baseline + top * size,
            (right - left) * size,
            (bottom - top) * size,
        ];
        let mut rotation = 0.0;

        if let Some((angle, pivot_x, pivot_y)) = text.rotation {
            let center = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
            let offset = [center[0] - pivot_x, center[1] - pivot_y];
            let (sin, cos) = angle.sin_cos();

            let rotated = [
                pivot_x + offset[0] * cos - offset[1] * sin,
                pivot_y + offset[0] * sin + offset[1] * cos,
            ];

            rect[0] = rotated[0] - rect[2] / 2.0;
            rect[1] = rotated[1] - rect[3] / 2.0;
            rotation = angle;
        }

        let rect = self.transform.rect(rect[0], rect[1], rect[2], rect[3]);
        let mut primitive = Primitive::glyph(rect, color.packed(), glyph.band_offset);

        primitive.rotation = rotation;
        self.apply_gradient(&mut primitive, gradient, Paint::Screen);
        self.emit(primitive);
    }

    fn apply_gradient(&self, primitive: &mut Primitive, gradient: Option<Color>, paint: Paint) {
        match paint {
            Paint::Hue => {
                primitive.gradient = Gradient::Hue as u32;
            }

            Paint::Horizontal | Paint::Vertical => {
                if let Some(gradient) = gradient {
                    primitive.fill_end = gradient.packed();
                    primitive.gradient = Gradient::Linear as u32;
                    primitive.extra[0] = if paint == Paint::Horizontal { 1.0 } else { 0.0 };
                    primitive.extra[1] = if paint == Paint::Vertical { 1.0 } else { 0.0 };
                }
            }

            Paint::Screen => {
                if let Some(gradient) = gradient {
                    primitive.fill_end = gradient.packed();
                    primitive.gradient = if self.classic {
                        Gradient::Classic as u32
                    } else {
                        Gradient::Flowing as u32
                    };
                }
            }
        }
    }

    fn fade(&self, color: Color) -> Color {
        if self.opacity >= 1.0 {
            return color;
        }

        color.with_alpha((color.alpha() as f32 * self.opacity) as i32)
    }

    fn visible(&self, [x, y, width, height]: [f32; 4], margin: f32) -> bool {
        let [left, top, right, bottom] = self.clip;

        right > left
            && bottom > top
            && x + width + margin >= left
            && y + height + margin >= top
            && x - margin <= right
            && y - margin <= bottom
    }

    fn emit(&mut self, mut primitive: Primitive) {
        let [_, _, width, height] = primitive.rect;

        let margin = primitive.shadow_radius * 2.0
            + width.max(height) * if primitive.rotation != 0.0 { 1.0 } else { 0.0 };

        if !self.visible(primitive.rect, margin) {
            return;
        }

        primitive.clip = self.clip;
        self.layers[self.layer].push(primitive);
    }
}

pub fn minecraft_color(code: char) -> Option<Color> {
    let value: u32 = match code.to_ascii_lowercase() {
        '0' => 0x000000,
        '1' => 0x0000AA,
        '2' => 0x00AA00,
        '3' => 0x00AAAA,
        '4' => 0xAA0000,
        '5' => 0xAA00AA,
        '6' => 0xFFAA00,
        '7' => 0xAAAAAA,
        '8' => 0x555555,
        '9' => 0x5555FF,
        'a' => 0x55FF55,
        'b' => 0x55FFFF,
        'c' => 0xFF5555,
        'd' => 0xFF55FF,
        'e' => 0xFFFF55,
        'f' => 0xFFFFFF,
        _ => return None,
    };

    Some(Color::rgb(
        (value >> 16) as u8,
        (value >> 8) as u8,
        value as u8,
    ))
}

fn parse_runs(text: &str, plain: bool) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut current = Run {
        text: String::new(),
        color: None,
        bold: false,
    };

    if plain || !text.contains('§') {
        current.text = text.to_owned();
        runs.push(current);

        return runs;
    }

    let characters: Vec<char> = text.chars().collect();
    let mut index = 0;

    while index < characters.len() {
        let character = characters[index];

        if character != '§' || index + 1 >= characters.len() {
            current.text.push(character);
            index += 1;
            continue;
        }

        let code = characters[index + 1];
        let mut next = Run {
            text: String::new(),
            color: current.color,
            bold: current.bold,
        };
        let mut consumed = 2;

        match code.to_ascii_lowercase() {
            'r' => {
                next.color = None;
                next.bold = false;
            }

            'l' => next.bold = true,
            'o' | 'n' | 'm' | 'k' => {}

            '#' if index + 8 <= characters.len() => {
                let hex: String = characters[index + 1..index + 8].iter().collect();

                match crate::ui::color::parse_hex(&hex) {
                    Some(color) => {
                        next.color = Some(color);
                        next.bold = false;
                        consumed = 8;
                    }

                    None => {
                        current.text.push(character);
                        index += 1;
                        continue;
                    }
                }
            }

            other => match minecraft_color(other) {
                Some(color) => {
                    next.color = Some(color);
                    next.bold = false;
                }

                None => {
                    current.text.push(character);
                    index += 1;
                    continue;
                }
            },
        }

        let previous = std::mem::replace(&mut current, next);

        if !previous.text.is_empty() {
            runs.push(previous);
        }

        index += consumed;
    }

    if !current.text.is_empty() {
        runs.push(current);
    }

    runs
}

fn scale_shadow(color: Color, strength: f32) -> Color {
    color.with_alpha((color.alpha_i() as f32 * strength).round() as i32)
}

fn tint_rgb(rgb: [u8; 3], tint: Color) -> Color {
    let [red, green, blue, alpha] = tint.to_array();
    let channel =
        |source: u8, factor: u8| ((u16::from(source) * u16::from(factor) + 127) / 255) as u8;

    Color::rgba(
        channel(rgb[0], red),
        channel(rgb[1], green),
        channel(rgb[2], blue),
        alpha,
    )
}
