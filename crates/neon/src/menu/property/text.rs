use crate::{
    feature::{Setting, Text as TextSetting},
    menu::{
        context::{GuiContext, Row, hovering, truncate_text},
        style,
    },
    ui::{
        animation::{self, Animator, Ease},
        canvas::{Canvas, Fill, Text},
        color::Rgba,
        font::FontFace,
        input::KeyEvent,
        text_box::TextBox,
    },
};

pub(super) struct TextState {
    pub(super) text_box: TextBox,
    highlight: Animator,
    last_blink: u64,
    show_caret: bool,
}

impl TextState {
    pub(super) fn new(text: &TextSetting) -> Self {
        let mut state = Self {
            text_box: TextBox::default(),
            highlight: Animator::new(160.0, Ease::QuadOut),
            last_blink: 0,
            show_caret: false,
        };

        state.sync(text);
        state
    }

    pub(super) fn sync(&mut self, text: &TextSetting) {
        let value = text.get();

        if self.text_box.value() != value {
            self.text_box.set_value(&value);
            self.text_box.set_caret(value.chars().count());
        }
    }
}

pub(super) fn render(
    canvas: &mut Canvas,
    ctx: &GuiContext,
    text: &TextSetting,
    row: Row,
    state: &mut TextState,
) -> f32 {
    let Row {
        mouse,
        alpha,
        x,
        y,
        width,
        label_reserve,
    } = row;

    let label_max_w = (width - label_reserve).max(0.0);
    let label = truncate_text(canvas, text.name(), FontFace::Medium, 7.0, label_max_w);
    let label_w = canvas.text_width(&label, FontFace::Medium, 7.0);

    canvas.text(
        Text::new(&label, x, y + 1.5, 7.0)
            .face(FontFace::Medium)
            .color(style::text_secondary(alpha)),
    );

    let box_x = x;
    let box_y = y + 10.5;
    let box_w = width;
    let box_h = 13.5;

    let hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
        && hovering(mouse[0], mouse[1], box_x, box_y, box_w, box_h);
    let hover_anim = state
        .highlight
        .set(hovered || state.text_box.focused())
        .update()
        .get();

    state.text_box.update(mouse, box_x, box_y, box_w, box_h);

    let mut box_fill = Fill::rect(box_x, box_y, box_w, box_h)
        .radius(style::CONTROL_RADIUS)
        .color(style::input_bg(alpha).mix(style::surface_elevated(alpha), hover_anim * 0.45));

    if state.text_box.focused() {
        box_fill = box_fill.outline(
            ctx.accent.with_alpha(style::scale_alpha(165.0, alpha)),
            0.75,
        );
    }

    canvas.fill(box_fill);

    let raw = state.text_box.value();
    let available = box_w - 10.0;
    let before = state.text_box.prefix(state.text_box.caret());
    let caret_offset = canvas.text_width(&before, FontFace::Medium, 7.0);

    let shift = (caret_offset - available + 1.0).max(0.0);
    let rendered_x = box_x + 5.0 - shift;

    canvas.scissor(box_x + 4.0, box_y, box_w - 8.0, box_h, |canvas| {
        if state.text_box.focused()
            && let Some((start, end)) = state.text_box.selection_range()
        {
            let start_x = rendered_x
                + canvas.text_width(&state.text_box.prefix(start), FontFace::Medium, 7.0);
            let end_x =
                rendered_x + canvas.text_width(&state.text_box.prefix(end), FontFace::Medium, 7.0);

            canvas.fill(
                Fill::rect(start_x, box_y + 2.5, end_x - start_x, 8.5)
                    .color(ctx.accent.with_alpha(style::scale_alpha(95.0, alpha))),
            );
        }

        canvas.text(
            Text::new(&raw, rendered_x, box_y + 3.75, 7.0)
                .face(FontFace::Medium)
                .color(style::text_primary(alpha)),
        );

        if state.text_box.focused() {
            let now = animation::millis();

            if now.saturating_sub(state.last_blink) > 500 {
                state.show_caret = !state.show_caret;
                state.last_blink = now;
            }

            if state.show_caret && state.text_box.selection_range().is_none() {
                let caret_x = (rendered_x + caret_offset).min(box_x + box_w - 5.0);

                canvas.fill(
                    Fill::rect(caret_x + 0.5, box_y + 3.0, 0.75, 7.5)
                        .color(style::text_primary(alpha)),
                );
            }
        }
    });

    let current = text.get();

    if raw != current {
        if !state.text_box.focused() {
            state.text_box.set_value(&current);
            state.text_box.set_caret(current.chars().count());
        } else {
            text.set(raw);
        }
    }

    label_w
}

pub(super) fn on_key(event: &KeyEvent, text_box: &mut TextBox) {
    if !text_box.focused() {
        return;
    }

    match event {
        KeyEvent::Key { key, modifiers } => {
            text_box.key_pressed(*key, *modifiers);
        }

        KeyEvent::Char(ch) => {
            text_box.char_typed(*ch);
        }

        KeyEvent::Paste(text) => {
            text_box.paste(text);
        }
    }
}
