use neon_ui::Color;

use crate::ui::{
    color::{Rgba, rgba},
    theme,
};

pub const PANEL_RADIUS: f32 = 7.0;
pub const CARD_RADIUS: f32 = 5.0;
pub const CONTROL_RADIUS: f32 = 4.0;
pub const PILL_RADIUS: f32 = 3.5;
pub const PANEL_WIDTH: f32 = 128.0;
pub const HEADER_HEIGHT: f32 = 21.0;

pub fn shell_bg(alpha: f32) -> Color {
    let a = if theme::blur_enabled() { 222.0 } else { 248.0 };

    rgba(19, 21, 28, scale_alpha(a, alpha))
}

pub fn header_bg(alpha: f32) -> Color {
    let a = if theme::blur_enabled() { 210.0 } else { 255.0 };

    rgba(26, 29, 39, scale_alpha(a, alpha))
}

pub fn drawer_bg(alpha: f32) -> Color {
    rgba(13, 15, 21, scale_alpha(225.0, alpha))
}

pub fn surface_elevated(alpha: f32) -> Color {
    rgba(34, 38, 50, scale_alpha(242.0, alpha))
}

pub fn surface_hover(alpha: f32) -> Color {
    rgba(46, 52, 68, scale_alpha(248.0, alpha))
}

pub fn input_bg(alpha: f32) -> Color {
    rgba(26, 30, 40, scale_alpha(240.0, alpha))
}

pub fn popup_bg(alpha: f32) -> Color {
    let a = if theme::blur_enabled() { 226.0 } else { 250.0 };

    rgba(21, 23, 31, scale_alpha(a, alpha))
}

pub fn divider(alpha: f32) -> Color {
    rgba(255, 255, 255, scale_alpha(22.0, alpha))
}

pub fn text_primary(alpha: f32) -> Color {
    rgba(248, 250, 255, scale_alpha(255.0, alpha))
}

pub fn text_secondary(alpha: f32) -> Color {
    rgba(200, 207, 222, scale_alpha(255.0, alpha))
}

pub fn text_muted(alpha: f32) -> Color {
    rgba(144, 152, 170, scale_alpha(255.0, alpha))
}

pub fn danger(alpha: f32) -> Color {
    rgba(242, 92, 92, scale_alpha(255.0, alpha))
}

pub fn contrast_on(color: Color, alpha: f32) -> Color {
    if color.luma() >= 175_000 {
        rgba(18, 20, 26, scale_alpha(255.0, alpha))
    } else {
        Color::WHITE.with_alpha(scale_alpha(255.0, alpha))
    }
}

pub fn scale_alpha(base: f32, factor: f32) -> i32 {
    (base * factor.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as i32
}
