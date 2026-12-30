use crate::{
    feature::Unit,
    menu::style,
    ui::{
        canvas::{Canvas, Text},
        font::FontFace,
    },
};

pub(super) fn unit_metrics(canvas: &mut Canvas, unit: Unit) -> (f32, f32) {
    let suffix = unit.suffix();

    if suffix.is_empty() {
        return (0.0, 0.0);
    }

    let gap = match unit {
        Unit::Number => 0.0,
        Unit::Degrees => 0.25,
        Unit::Percentage => 0.5,
        Unit::Ticks | Unit::Milliseconds | Unit::Seconds => 1.25,
    };
    let width = canvas.text_width(suffix, FontFace::Medium, 5.5);

    (gap, width)
}

pub(super) fn draw_unit(canvas: &mut Canvas, unit: Unit, x: f32, val_y: f32, anim_alpha: f32) {
    let suffix = unit.suffix();

    if suffix.is_empty() {
        return;
    }

    let y_offset = match unit {
        Unit::Degrees => 0.0,
        _ => 0.75,
    };

    canvas.text(
        Text::new(suffix, x, val_y + y_offset, 5.5)
            .face(FontFace::Medium)
            .color(style::text_muted(anim_alpha)),
    );
}

pub(super) fn round_step(value: f64, step: f64) -> f64 {
    if step <= 0.0 {
        return value;
    }

    (value / step).round() * step
}
