use neon_ui::Color;

use crate::{
    feature::{RangeControl, format_number},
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

pub(super) struct RangeState {
    pub(super) dragging_left: bool,
    pub(super) dragging_right: bool,
    pub(super) left_box: TextBox,
    pub(super) right_box: TextBox,
    animated_left: f32,
    animated_right: f32,
    left_hovered: bool,
    right_hovered: bool,
    slider_hovered: bool,
}

impl RangeState {
    pub(super) fn new(range: &dyn RangeControl) -> Self {
        let mut state = Self {
            dragging_left: false,
            dragging_right: false,
            left_box: TextBox::default(),
            right_box: TextBox::default(),
            animated_left: -1.0,
            animated_right: -1.0,
            left_hovered: false,
            right_hovered: false,
            slider_hovered: false,
        };

        state.reset(range);
        state
    }

    pub(super) fn reset(&mut self, range: &dyn RangeControl) {
        let [low, high] = range.ends();

        self.dragging_left = false;
        self.dragging_right = false;
        self.slider_hovered = false;
        self.left_hovered = false;
        self.right_hovered = false;
        self.left_box.set_focused(false);
        self.right_box.set_focused(false);
        self.left_box
            .set_value(&format_number(low, range.is_whole()));
        self.right_box
            .set_value(&format_number(high, range.is_whole()));
    }
}

pub(super) fn render(
    canvas: &mut Canvas,
    ctx: &GuiContext,
    range: &dyn RangeControl,
    row: Row,
    state: &mut RangeState,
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
    let [low, high] = range.ends();

    let left_str = if state.left_box.focused() {
        state.left_box.value()
    } else {
        format_number(low, range.is_whole())
    };
    let right_str = if state.right_box.focused() {
        state.right_box.value()
    } else {
        format_number(high, range.is_whole())
    };
    let sep = "-";
    let (unit_gap, unit_width) = unit_metrics(canvas, range.unit());
    let left_w = canvas.text_width(&left_str, FontFace::Medium, 6.5);
    let sep_w = canvas.text_width(sep, FontFace::Medium, 6.5);
    let right_w = canvas.text_width(&right_str, FontFace::Medium, 6.5);
    let pill_h = 10.5;
    let pill_y = y + 1.0;

    let right_pill_w = right_w + unit_gap + unit_width + 5.0;
    let right_pill_x = x + width - right_pill_w;
    let sep_x = right_pill_x - sep_w - 2.0;
    let left_pill_w = left_w + unit_gap + unit_width + 5.0;

    let left_pill_x = sep_x - left_pill_w - 2.0;
    let label_max_w = (left_pill_x - 4.0 - x - label_reserve).max(0.0);
    let label = truncate_text(canvas, range.name(), FontFace::Medium, 7.0, label_max_w);
    let label_w = canvas.text_width(&label, FontFace::Medium, 7.0);

    canvas.text(
        Text::new(&label, x, y + 2.75, 7.0)
            .face(FontFace::Medium)
            .color(style::text_primary(alpha)),
    );

    state.left_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
        && hovering(mouse[0], mouse[1], left_pill_x, pill_y, left_pill_w, pill_h);
    state.right_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
        && hovering(
            mouse[0],
            mouse[1],
            right_pill_x,
            pill_y,
            right_pill_w,
            pill_h,
        );

    for (pill_x, pill_w, text_w, text, focused, hovered, tbox) in [
        (
            left_pill_x,
            left_pill_w,
            left_w,
            &left_str,
            state.left_box.focused(),
            state.left_hovered,
            &state.left_box,
        ),
        (
            right_pill_x,
            right_pill_w,
            right_w,
            &right_str,
            state.right_box.focused(),
            state.right_hovered,
            &state.right_box,
        ),
    ] {
        let mut pill_fill = Fill::rect(pill_x, pill_y, pill_w, pill_h)
            .radius(3.0)
            .color(if focused || hovered {
                style::surface_hover(alpha)
            } else {
                style::input_bg(alpha)
            });

        if focused {
            pill_fill = pill_fill.outline(accent.with_alpha(style::scale_alpha(175.0, alpha)), 0.5);
        }

        let val_x = pill_x + 2.5;
        let val_y = pill_y + 2.75;

        canvas.fill(pill_fill);
        canvas.text(
            Text::new(text, val_x, val_y, 6.5)
                .face(FontFace::Medium)
                .color(accent),
        );
        draw_unit(
            canvas,
            range.unit(),
            val_x + text_w + unit_gap,
            val_y,
            alpha,
        );

        if focused && (animation::millis() / 500).is_multiple_of(2) {
            let caret_x =
                pill_x + 2.5 + canvas.text_width(&tbox.prefix(tbox.caret()), FontFace::Medium, 6.5);

            canvas.fill(
                Fill::rect(caret_x, pill_y + 2.75, 0.75, 6.5).color(style::text_primary(alpha)),
            );
        }
    }

    canvas.text(
        Text::new(sep, sep_x, pill_y + 2.0, 6.5)
            .face(FontFace::Medium)
            .color(style::text_muted(alpha)),
    );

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

    let (min, max) = range.bounds();

    if state.dragging_left || state.dragging_right {
        let ratio = ((mouse[0] - slider_x) / slider_w).clamp(0.0, 1.0);
        let value =
            round_step(min + f64::from(ratio) * (max - min), range.step_size()).clamp(min, max);
        let [cur_low, cur_high] = range.ends();

        if state.dragging_left && !state.dragging_right {
            if (ratio - state.animated_right).abs() < (ratio - state.animated_left).abs() {
                state.dragging_left = false;
                state.dragging_right = true;
                range.set_ends([cur_low, value]);
            } else {
                range.set_ends([value, cur_high]);
            }
        } else {
            range.set_ends([cur_low, value]);
        }

        let [next_low, next_high] = range.ends();

        state
            .left_box
            .set_value(&format_number(next_low, range.is_whole()));
        state
            .right_box
            .set_value(&format_number(next_high, range.is_whole()));
    }

    let [cur_low, cur_high] = range.ends();
    let target_l = if max > min {
        ((cur_low - min) / (max - min)).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let target_r = if max > min {
        ((cur_high - min) / (max - min)).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let speed = (0.028 * animation::delta()).clamp(0.0, 1.0);

    state.animated_left = if state.animated_left < 0.0 {
        target_l
    } else {
        state.animated_left + (target_l - state.animated_left) * speed
    };
    state.animated_right = if state.animated_right < 0.0 {
        target_r
    } else {
        state.animated_right + (target_r - state.animated_right) * speed
    };

    canvas.fill(
        Fill::rect(slider_x, slider_y, slider_w, slider_h)
            .radius(1.5)
            .color(rgba(44, 49, 63, style::scale_alpha(255.0, alpha))),
    );

    let fill_x = slider_x + slider_w * state.animated_left;
    let fill_w = slider_w * (state.animated_right - state.animated_left);

    if fill_w > 0.0 {
        canvas.fill(
            Fill::rect(fill_x, slider_y, fill_w, slider_h)
                .radius(1.5)
                .color(accent),
        );
    }

    let thumb_r = if state.slider_hovered || state.dragging_left || state.dragging_right {
        3.5
    } else {
        2.75
    };

    for pct in [state.animated_left, state.animated_right] {
        canvas.fill(
            Fill::circle(
                slider_x + slider_w * pct,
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
    }

    label_w
}

pub(super) fn on_mouse(
    event: &MouseEvent,
    range: &dyn RangeControl,
    state: &mut RangeState,
) -> bool {
    if !event.clicked(Button::Left) {
        return false;
    }

    if state.left_hovered {
        if state.right_box.focused() {
            sync_text(range, &mut state.right_box, false);
            state.right_box.set_focused(false);
        }

        let next = !state.left_box.focused();

        if state.left_box.focused() && !next {
            sync_text(range, &mut state.left_box, true);
        }

        state.left_box.set_focused(next);

        if next {
            state.left_box.set_caret(state.left_box.len());
        }

        return true;
    }

    if state.right_hovered {
        if state.left_box.focused() {
            sync_text(range, &mut state.left_box, true);
            state.left_box.set_focused(false);
        }

        let next = !state.right_box.focused();

        if state.right_box.focused() && !next {
            sync_text(range, &mut state.right_box, false);
        }

        state.right_box.set_focused(next);

        if next {
            state.right_box.set_caret(state.right_box.len());
        }

        return true;
    }

    if state.slider_hovered {
        if state.left_box.focused() {
            sync_text(range, &mut state.left_box, true);
            state.left_box.set_focused(false);
        }

        if state.right_box.focused() {
            sync_text(range, &mut state.right_box, false);
            state.right_box.set_focused(false);
        }

        state.dragging_left = true;
        state.dragging_right = false;

        return true;
    }

    if state.left_box.focused() {
        sync_text(range, &mut state.left_box, true);
        state.left_box.set_focused(false);
    }

    if state.right_box.focused() {
        sync_text(range, &mut state.right_box, false);
        state.right_box.set_focused(false);
    }

    false
}

pub(super) fn on_key(event: &KeyEvent, range: &dyn RangeControl, state: &mut RangeState) {
    if state.left_box.focused() {
        handle_key(event, range, &mut state.left_box, true);
    } else if state.right_box.focused() {
        handle_key(event, range, &mut state.right_box, false);
    }
}

fn sync_text(range: &dyn RangeControl, text_box: &mut TextBox, is_left: bool) {
    let text = text_box.value();
    let [low, high] = range.ends();

    if let Ok(parsed) = text.trim().parse::<f64>() {
        if is_left {
            range.set_ends([parsed, high]);
        } else {
            range.set_ends([low, parsed]);
        }
    }

    let [next_low, next_high] = range.ends();

    text_box.set_value(&format_number(
        if is_left { next_low } else { next_high },
        range.is_whole(),
    ));
}

fn handle_key(event: &KeyEvent, range: &dyn RangeControl, text_box: &mut TextBox, is_left: bool) {
    match event {
        KeyEvent::Key { key, modifiers } => {
            if text_box.key_pressed(*key, *modifiers) && !text_box.focused() {
                sync_text(range, text_box, is_left);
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
