use neon_ui::Color;

use super::{
    Rect, contains,
    motion::{Motion, Slot},
};
use crate::{
    account::AccountView,
    menu::{style, truncate_text},
    ui::{
        animation,
        canvas::{Align, Canvas, Fill, Text},
        color::{Rgba, rgba},
        font::FontFace,
        icons,
        text_box::TextBox,
    },
};

pub const BUTTON_H: f32 = 22.0;
pub const FIELD_H: f32 = 22.0;

const BUTTON_TEXT: f32 = 7.75;
const BUTTON_ICON: f32 = 8.5;
const BUTTON_ICON_GAP: f32 = 2.75;
const ICON_BASELINE_NUDGE: f32 = 0.25;
const FIELD_TEXT: f32 = 7.75;
const FIELD_PAD: f32 = 7.0;
const MASK_LIMIT: usize = 24;
const CARET_BLINK_MS: u64 = 500;
const SPINNER_TURN_MS: u64 = 1000;

#[derive(Clone, Copy)]
pub struct Look {
    pub accent: Color,
    pub mouse: [f32; 2],
    pub pressed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Selected,
    Danger,
    Disabled,
}

pub struct FieldStyle<'s> {
    pub placeholder: &'s str,
    pub masked: bool,
    pub trailing: f32,
}

impl Look {
    pub fn hovers(&self, rect: Rect) -> bool {
        contains(rect, self.mouse)
    }
}

pub fn warning() -> Color {
    rgba(245, 180, 65, 255)
}

pub fn label(
    canvas: &mut Canvas,
    text: &str,
    face: FontFace,
    size: f32,
    x: f32,
    center_y: f32,
    color: Color,
) -> f32 {
    canvas.text(
        Text::new(text, x, center_y - size * 0.375, size)
            .face(face)
            .color(color),
    )
}

pub fn centered_label(
    canvas: &mut Canvas,
    text: &str,
    face: FontFace,
    size: f32,
    center: [f32; 2],
    color: Color,
) {
    canvas.text(
        Text::new(text, center[0], center[1] - size * 0.375, size)
            .face(face)
            .align(Align::Center)
            .color(color),
    );
}

pub fn icon(canvas: &mut Canvas, icon: &str, size: f32, center: [f32; 2], color: Color) {
    canvas.text(
        Text::icon(icon, center[0], center[1] - size * 0.5, size)
            .align(Align::Center)
            .color(color),
    );
}

pub fn spinner(canvas: &mut Canvas, size: f32, center: [f32; 2], color: Color) {
    let turn = (animation::millis() % SPINNER_TURN_MS) as f32 / SPINNER_TURN_MS as f32;

    canvas.text(
        Text::icon(
            icons::LOADER_CIRCLE,
            center[0],
            center[1] - size * 0.5,
            size,
        )
        .align(Align::Center)
        .color(color)
        .rotate(turn * std::f32::consts::TAU, center[0], center[1]),
    );
}

pub fn icon_tile(canvas: &mut Canvas, glyph: &str, [x, y]: [f32; 2], size: f32, color: Color) {
    canvas.fill(
        Fill::rect(x, y, size, size)
            .radius(style::CARD_RADIUS)
            .color(color.with_alpha(40)),
    );
    icon(
        canvas,
        glyph,
        size * 0.5,
        [x + size * 0.5, y + size * 0.5],
        color,
    );
}

pub fn avatar(
    canvas: &mut Canvas,
    look: Look,
    account: &AccountView,
    [x, y]: [f32; 2],
    size: f32,
    active: bool,
) {
    if let Some(head) = &account.head {
        canvas.rounded_image(head, x, y, size, size, style::CARD_RADIUS);

        return;
    }

    let tint = if active {
        look.accent
    } else {
        style::text_secondary(1.0)
    };
    let initial = account
        .name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();

    canvas.fill(
        Fill::rect(x, y, size, size)
            .radius(style::CARD_RADIUS)
            .color(tint.with_alpha(if active { 48 } else { 26 })),
    );
    centered_label(
        canvas,
        &initial,
        FontFace::Semibold,
        size * 0.5,
        [x + size * 0.5, y + size * 0.5],
        tint,
    );
}

pub fn button(
    canvas: &mut Canvas,
    motion: &mut Motion,
    look: Look,
    rect: Rect,
    kind: ButtonStyle,
    glyph: Option<&str>,
    text: &'static str,
) {
    let [x, y, width, height] = rect;
    let hovered = look.hovers(rect);

    let (fill, tint) = match (kind, hovered) {
        (ButtonStyle::Primary, true) => (look.accent, style::contrast_on(look.accent, 1.0)),
        (ButtonStyle::Primary, false) => (
            look.accent.with_alpha(215),
            style::contrast_on(look.accent, 1.0),
        ),
        (ButtonStyle::Secondary, true) => (style::surface_hover(1.0), style::text_primary(1.0)),
        (ButtonStyle::Secondary, false) => (style::surface_elevated(1.0), style::text_primary(1.0)),
        (ButtonStyle::Selected, true) => (look.accent.with_alpha(60), look.accent),
        (ButtonStyle::Selected, false) => (look.accent.with_alpha(42), look.accent),
        (ButtonStyle::Danger, true) => (style::danger(0.42), style::text_primary(1.0)),
        (ButtonStyle::Danger, false) => (style::danger(0.2), style::danger(1.0)),
        (ButtonStyle::Disabled, _) => (style::surface_elevated(0.6), style::text_muted(0.7)),
    };
    let held = hovered && look.pressed && kind != ButtonStyle::Disabled;
    let fill = motion.color(Slot::ButtonFill(text), fill);
    let tint = motion.color(Slot::ButtonText(text), tint);
    let press = motion.value(Slot::ButtonPress(text), if held { 1.0 } else { 0.0 });

    let icon_w = if glyph.is_some() {
        BUTTON_TEXT + BUTTON_ICON_GAP
    } else {
        0.0
    };
    let text_w = canvas.text_width(text, FontFace::Semibold, BUTTON_TEXT);

    let start = x + (width - icon_w - text_w) * 0.5;
    let center = [x + width * 0.5, y + height * 0.5];

    canvas.scaled_around(center[0], center[1], 1.0 - 0.03 * press, |canvas| {
        canvas.fill(
            Fill::rect(x, y, width, height)
                .radius(style::CARD_RADIUS)
                .color(fill),
        );

        if let Some(glyph) = glyph {
            icon(
                canvas,
                glyph,
                BUTTON_ICON,
                [start + BUTTON_TEXT * 0.5, center[1] + ICON_BASELINE_NUDGE],
                tint,
            );
        }

        label(
            canvas,
            text,
            FontFace::Semibold,
            BUTTON_TEXT,
            start + icon_w,
            center[1],
            tint,
        );
    });
}

pub fn icon_button(
    canvas: &mut Canvas,
    motion: &mut Motion,
    look: Look,
    rect: Rect,
    glyph: &'static str,
    hover_color: Color,
) {
    let [x, y, width, height] = rect;
    let hovered = look.hovers(rect);

    let fill = motion.color(
        Slot::IconFill(glyph),
        hover_color.with_alpha(if hovered { 36 } else { 0 }),
    );
    let tint = motion.color(
        Slot::IconTint(glyph),
        if hovered {
            hover_color
        } else {
            style::text_muted(1.0)
        },
    );

    canvas.fill(
        Fill::rect(x, y, width, height)
            .radius(style::CONTROL_RADIUS)
            .color(fill),
    );
    icon(
        canvas,
        glyph,
        height * 0.52,
        [x + width * 0.5, y + height * 0.5],
        tint,
    );
}

pub fn text_field(
    canvas: &mut Canvas,
    motion: &mut Motion,
    look: Look,
    field: &TextBox,
    rect: Rect,
    field_style: FieldStyle,
) {
    let [x, y, width, height] = rect;
    let focused = field.focused();

    let center_y = y + height * 0.5;

    let fill = motion.color(
        Slot::FieldFill,
        if look.hovers(rect) && !focused {
            style::surface_hover(1.0)
        } else {
            style::input_bg(1.0)
        },
    );
    let focus = motion.value(Slot::FieldFocus, if focused { 1.0 } else { 0.0 });

    canvas.fill(
        Fill::rect(x, y, width, height)
            .radius(style::CARD_RADIUS)
            .color(fill)
            .outline(
                look.accent.with_alpha(style::scale_alpha(170.0, focus)),
                0.75,
            ),
    );

    let text_x = x + FIELD_PAD;
    let text_w = (width - FIELD_PAD * 2.0 - field_style.trailing).max(10.0);

    if field.is_empty() && !focused {
        label(
            canvas,
            field_style.placeholder,
            FontFace::Medium,
            FIELD_TEXT,
            text_x,
            center_y,
            style::text_muted(0.85),
        );

        return;
    }

    let shown = |length: usize| {
        if field_style.masked {
            "\u{2022}".repeat(length.min(MASK_LIMIT))
        } else {
            field.prefix(length)
        }
    };
    let caret_w = canvas.text_width(&shown(field.caret()), FontFace::Medium, FIELD_TEXT);
    let origin = text_x - (caret_w - text_w + 2.0).max(0.0);
    let caret_visible = (animation::millis() / CARET_BLINK_MS).is_multiple_of(2);

    canvas.scissor(text_x, y, text_w, height, |canvas| {
        let selection = field.selection_range().filter(|_| focused);

        if let Some((start, end)) = selection {
            let start_w = canvas.text_width(&shown(start), FontFace::Medium, FIELD_TEXT);
            let end_w = canvas.text_width(&shown(end), FontFace::Medium, FIELD_TEXT);

            canvas.fill(
                Fill::rect(origin + start_w, center_y - 5.5, end_w - start_w, 11.0)
                    .color(look.accent.with_alpha(95)),
            );
        }

        label(
            canvas,
            &shown(field.len()),
            FontFace::Medium,
            FIELD_TEXT,
            origin,
            center_y,
            style::text_primary(1.0),
        );

        if focused && caret_visible && selection.is_none() {
            canvas.fill(
                Fill::rect(origin + caret_w, center_y - 5.0, 0.75, 10.0)
                    .color(style::text_primary(1.0)),
            );
        }
    });
}

pub fn fitted_label(
    canvas: &mut Canvas,
    text: &str,
    face: FontFace,
    size: f32,
    origin: [f32; 2],
    max_width: f32,
    color: Color,
) {
    let fitted = truncate_text(canvas, text, face, size, max_width);

    label(canvas, &fitted, face, size, origin[0], origin[1], color);
}

pub fn paragraph(
    canvas: &mut Canvas,
    text: &str,
    [x, y]: [f32; 2],
    max_width: f32,
    max_lines: usize,
) -> f32 {
    const SIZE: f32 = 7.5;
    const LINE_H: f32 = 10.5;

    let lines = wrap(canvas, text, SIZE, max_width);
    let shown = lines.len().min(max_lines);

    for (index, line) in lines.iter().take(shown).enumerate() {
        fitted_label(
            canvas,
            line,
            FontFace::Medium,
            SIZE,
            [x, y + LINE_H * (index as f32 + 0.5)],
            max_width,
            style::text_secondary(1.0),
        );
    }

    y + shown as f32 * LINE_H
}

fn wrap(canvas: &mut Canvas, text: &str, size: f32, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_owned()
        } else {
            format!("{current} {word}")
        };

        if current.is_empty() || canvas.text_width(&candidate, FontFace::Medium, size) <= max_width
        {
            current = candidate;
        } else {
            lines.push(std::mem::replace(&mut current, word.to_owned()));
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }

    lines
}
