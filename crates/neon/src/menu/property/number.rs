use neon_ui::Color;

use crate::{
    feature::{NumberControl, format_number},
    menu::{
        context::{GuiContext, Row, hovering, truncate_text},
        property::numeric::{draw_unit, round_step, unit_metrics},
        style,
    },
    ui::{
        animation,
        canvas::{Canvas, Fill, Text},
        color::{Rgba, rgba},
        font::FontFace,
        input::{Button, KeyEvent, MouseEvent},
        text_box::TextBox,
    },
};

pub(super) struct NumberState {
    pub(super) dragging: bool,
    pub(super) text_box: TextBox,
    animated: f32,
    text_hovered: bool,
    slider_hovered: bool,
}

impl NumberState {
    pub(super) fn new(number: &dyn NumberControl) -> Self {
        let mut state = Self {
            dragging: false,
            text_box: TextBox::default(),
            animated: -1.0,
            text_hovered: false,
            slider_hovered: false,
        };

        state.reset(number);
        state
    }

    pub(super) fn reset(&mut self, number: &dyn NumberControl) {
        self.dragging = false;
        self.slider_hovered = false;
        self.text_hovered = false;
        self.text_box.set_focused(false);
        self.text_box
            .set_value(&format_number(number.get(), number.is_whole()));
    }
}

pub(super) fn render(
    canvas: &mut Canvas,
    ctx: &GuiContext,
    number: &dyn NumberControl,
    row: Row,
    state: &mut NumberState,
) -> f32 {
    let Row {
        mouse,
        alpha,
        x,
        y,
        width,
        label_reserve,
    } = row;
    let accent = ctx.accent.with_alpha(style::scale_alpha(255.0, alpha));

    let display = if state.text_box.focused() {
        state.text_box.value()
    } else {
        format_number(number.get(), number.is_whole())
    };
    let (unit_gap, unit_width) = unit_metrics(canvas, number.unit());
    let val_width = canvas.text_width(&display, FontFace::Medium, 6.5);

    let pill_w = val_width + unit_gap + unit_width + 6.0;
    let pill_h = 10.5;
    let pill_x = x + width - pill_w;
    let pill_y = y + 1.0;
    let label_max_w = (pill_x - 4.0 - x - label_reserve).max(0.0);
    let label = truncate_text(canvas, number.name(), FontFace::Medium, 7.0, label_max_w);
    let label_w = canvas.text_width(&label, FontFace::Medium, 7.0);

    canvas.text(
        Text::new(&label, x, y + 2.75, 7.0)
            .face(FontFace::Medium)
            .color(style::text_primary(alpha)),
    );

    state.text_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
        && hovering(mouse[0], mouse[1], pill_x, pill_y, pill_w, pill_h);

    let mut pill_fill = Fill::rect(pill_x, pill_y, pill_w, pill_h)
        .radius(3.0)
        .color(if state.text_box.focused() || state.text_hovered {
            style::surface_hover(alpha)
        } else {
            style::input_bg(alpha)
        });

    if state.text_box.focused() {
        pill_fill = pill_fill.outline(accent.with_alpha(style::scale_alpha(175.0, alpha)), 0.5);
    }

    canvas.fill(pill_fill);

    let val_x = pill_x + 3.0;
    let val_y = pill_y + 2.75;

    canvas.text(
        Text::new(&display, val_x, val_y, 6.5)
            .face(FontFace::Medium)
            .color(accent),
    );
    draw_unit(
        canvas,
        number.unit(),
        val_x + val_width + unit_gap,
        val_y,
        alpha,
    );

    if state.text_box.focused() && (animation::millis() / 500).is_multiple_of(2) {
        let caret_x = val_x
            + canvas.text_width(
                &state.text_box.prefix(state.text_box.caret()),
                FontFace::Medium,
                6.5,
            );

        canvas.fill(Fill::rect(caret_x, val_y, 0.75, 6.5).color(style::text_primary(alpha)));
    }

    let slider_x = x;
    let slider_y = y + 14.5;
    let slider_w = width;
    let slider_h = 2.5;

    state.slider_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
        && hovering(
            mouse[0],
            mouse[1],
            slider_x - 2.0,
            slider_y - 4.0,
            slider_w + 4.0,
            slider_h + 8.0,
        );

    let (min, max) = number.bounds();

    if state.dragging {
        let diff = (mouse[0] - slider_x).clamp(0.0, slider_w) as f64;
        let raw = min + (diff / slider_w as f64) * (max - min);
        let stepped = round_step(raw, number.step_size()).clamp(min, max);

        number.set(stepped);
        state
            .text_box
            .set_value(&format_number(number.get(), number.is_whole()));
    }

    let target = if max > min {
        ((number.get() - min) / (max - min)).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    if state.animated < 0.0 {
        state.animated = target;
    } else {
        let speed = (0.028 * animation::delta()).clamp(0.0, 1.0);

        state.animated += (target - state.animated) * speed;
    }

    canvas.fill(
        Fill::rect(slider_x, slider_y, slider_w, slider_h)
            .radius(1.5)
            .color(rgba(44, 49, 63, style::scale_alpha(255.0, alpha))),
    );

    if state.animated > 0.0 {
        canvas.fill(
            Fill::rect(slider_x, slider_y, slider_w * state.animated, slider_h)
                .radius(1.5)
                .color(accent),
        );
    }

    let thumb_r = if state.slider_hovered || state.dragging {
        3.5
    } else {
        2.75
    };

    canvas.fill(
        Fill::circle(
            slider_x + slider_w * state.animated,
            slider_y + slider_h * 0.5,
            thumb_r,
        )
        .color(style::text_primary(alpha))
        .outline(accent, 0.75)
        .shadow(
            2.5,
            Color::BLACK.with_alpha(style::scale_alpha(160.0, alpha)),
        ),
    );

    label_w
}

pub(super) fn on_mouse(
    event: &MouseEvent,
    number: &dyn NumberControl,
    state: &mut NumberState,
) -> bool {
    if !event.clicked(Button::Left) {
        return false;
    }

    if state.text_hovered {
        let next = !state.text_box.focused();

        if state.text_box.focused() && !next {
            sync_text(number, &mut state.text_box);
        }

        state.text_box.set_focused(next);

        if next {
            state.text_box.set_caret(state.text_box.len());
        }

        state.dragging = false;

        return true;
    }

    if state.slider_hovered {
        if state.text_box.focused() {
            sync_text(number, &mut state.text_box);
            state.text_box.set_focused(false);
        }

        state.dragging = true;

        return true;
    }

    if state.text_box.focused() {
        sync_text(number, &mut state.text_box);
        state.text_box.set_focused(false);
    }

    false
}

pub(super) fn on_key(event: &KeyEvent, number: &dyn NumberControl, text_box: &mut TextBox) {
    if !text_box.focused() {
        return;
    }

    match event {
        KeyEvent::Key { key, modifiers } => {
            if text_box.key_pressed(*key, *modifiers) && !text_box.focused() {
                sync_text(number, text_box);
            }
        }

        KeyEvent::Char(ch) if "0123456789.+- ".contains(*ch) => {
            text_box.char_typed(*ch);
        }

        KeyEvent::Paste(text) => {
            text_box.paste(text);
        }

        _ => {}
    }
}

fn sync_text(number: &dyn NumberControl, text_box: &mut TextBox) {
    let text = text_box.value();

    if let Ok(parsed) = text.trim().parse::<f64>() {
        number.set(parsed);
    }

    text_box.set_value(&format_number(number.get(), number.is_whole()));
}
