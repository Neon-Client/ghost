use neon_ui::Color;

use crate::{
    feature::{Setting, Toggle},
    menu::{
        context::{GuiContext, Row, hovering, truncate_text},
        style,
    },
    ui::{
        animation::{Animator, Ease},
        canvas::{Canvas, Fill, Text},
        color::{Rgba, rgba},
        font::FontFace,
    },
};

pub(super) struct ToggleState {
    pub(super) hovered: bool,
    value: Animator,
    hover: Animator,
}

impl ToggleState {
    pub(super) fn new(toggle: &Toggle) -> Self {
        Self {
            hovered: false,
            value: Animator::new(130.0, Ease::QuadOut).with_value(if toggle.get() {
                1.0
            } else {
                0.0
            }),
            hover: Animator::new(100.0, Ease::QuadOut),
        }
    }
}

pub(super) fn render(
    canvas: &mut Canvas,
    ctx: &GuiContext,
    toggle: &Toggle,
    row: Row,
    state: &mut ToggleState,
) -> f32 {
    let Row {
        mouse,
        alpha,
        x,
        y,
        width,
        label_reserve,
    } = row;
    let switch_w = 16.0;
    let switch_h = 9.0;

    let switch_x = x + width - switch_w;
    let switch_y = y + 3.25;

    state.hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
        && hovering(mouse[0], mouse[1], x, y, width, 15.5);

    let checked = state.value.set(toggle.get()).update().get();
    let hover = state.hover.set(state.hovered).update().get();
    let accent = ctx.accent.with_alpha(style::scale_alpha(255.0, alpha));
    let unchecked = rgba(48, 53, 68, style::scale_alpha(255.0, alpha))
        .mix(rgba(62, 68, 86, style::scale_alpha(255.0, alpha)), hover);

    let checked_col = accent.mix(accent.add_rgb(16.0), hover);
    let thumb = style::text_primary(alpha).mix(style::contrast_on(ctx.accent, alpha), checked);

    let label_max_w = (switch_x - 4.0 - x - label_reserve).max(0.0);
    let label = truncate_text(canvas, toggle.name(), FontFace::Medium, 7.0, label_max_w);
    let label_w = canvas.text_width(&label, FontFace::Medium, 7.0);

    canvas.text(
        Text::new(&label, x, y + 4.25, 7.0)
            .face(FontFace::Medium)
            .color(style::text_primary(alpha)),
    );

    canvas.fill(
        Fill::rect(switch_x, switch_y, switch_w, switch_h)
            .radius(switch_h * 0.5)
            .color(unchecked.mix(checked_col, checked)),
    );

    canvas.fill(
        Fill::circle(
            switch_x + 4.5 + 7.0 * checked,
            switch_y + switch_h * 0.5,
            3.25,
        )
        .color(thumb)
        .shadow(
            2.0,
            Color::BLACK.with_alpha(style::scale_alpha(130.0, alpha)),
        ),
    );

    label_w
}
