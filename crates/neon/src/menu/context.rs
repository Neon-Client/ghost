use neon_ui::Color;

use crate::{
    menu::style,
    ui::{
        canvas::{Canvas, Fill, Text},
        color::rgba,
        font::FontFace,
        theme,
    },
};

pub const POPUP_LAYER: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupId {
    Property {
        category: usize,
        feature: usize,
        group: Option<usize>,
        property: usize,
    },
    DockAccent,
}

#[derive(Clone, Debug)]
pub struct TooltipRequest {
    pub lines: Vec<String>,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub centered: bool,
    pub above: bool,
    pub alpha: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub mouse: [f32; 2],
    pub alpha: f32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub label_reserve: f32,
}

pub struct GuiContext {
    pub accent: Color,
    pub search: String,
    pub active_popup: Option<PopupId>,
    pub popup_bounds: Option<[f32; 4]>,
    pub viewport: [f32; 2],
    pub tooltip: Option<TooltipRequest>,
}

impl GuiContext {
    pub fn new() -> Self {
        Self {
            accent: theme::accent(),
            search: String::new(),
            active_popup: None,
            popup_bounds: None,
            viewport: [960.0, 540.0],
            tooltip: None,
        }
    }

    pub fn is_popup_blocking(&self, x: f32, y: f32) -> bool {
        self.popup_bounds
            .is_some_and(|bounds| hovering(x, y, bounds[0], bounds[1], bounds[2], bounds[3]))
    }

    pub fn set_active_popup(&mut self, id: PopupId) {
        self.active_popup = Some(id);
    }

    pub fn close_popup(&mut self) {
        self.active_popup = None;
        self.popup_bounds = None;
    }

    pub fn request_tooltip(&mut self, request: TooltipRequest) {
        self.tooltip = Some(request);
    }

    pub fn render_tooltip(&mut self, canvas: &mut Canvas) {
        let Some(request) = self.tooltip.take() else {
            return;
        };

        if request.lines.is_empty() || request.alpha <= 0.001 {
            return;
        }

        let mut max_width: f32 = 0.0;

        const TOOLTIP_SCALE: f32 = 7.5;

        for line in &request.lines {
            max_width = max_width.max(canvas.text_width(line, FontFace::Medium, TOOLTIP_SCALE));
        }

        const TOOLTIP_PADDING_X: f32 = 6.0;
        const TOOLTIP_LINE_SPACING: f32 = 2.0;
        const TOOLTIP_PADDING_Y: f32 = 4.5;

        let total_width = max_width + TOOLTIP_PADDING_X * 2.0;
        let total_height = request.lines.len() as f32 * (TOOLTIP_SCALE + TOOLTIP_LINE_SPACING)
            - TOOLTIP_LINE_SPACING
            + TOOLTIP_PADDING_Y * 2.0;

        let mut x = if request.centered {
            request.anchor_x - total_width * 0.5
        } else {
            request.anchor_x
        };
        let mut y = if request.above {
            request.anchor_y - total_height - 4.0
        } else {
            request.anchor_y
        };

        if !request.centered && x + total_width > self.viewport[0] - 4.0 {
            x = request.anchor_x - total_width - 14.0;
        }

        x = x.clamp(4.0, (self.viewport[0] - total_width - 4.0).max(4.0));

        if !request.above && y + total_height > self.viewport[1] - 4.0 {
            y = request.anchor_y - total_height - 14.0;
        }

        y = y.clamp(4.0, (self.viewport[1] - total_height - 4.0).max(4.0));

        canvas.on_layer(2, |canvas| {
            canvas.fill(
                Fill::rect(x, y, total_width, total_height)
                    .radius(style::CARD_RADIUS)
                    .color(style::popup_bg(request.alpha))
                    .blur_alpha(if theme::blur_enabled() {
                        request.alpha
                    } else {
                        0.0
                    })
                    .shadow(6.0, rgba(0, 0, 0, style::scale_alpha(175.0, request.alpha))),
            );

            let mut current_y = y + TOOLTIP_PADDING_Y;

            for line in &request.lines {
                canvas.text(
                    Text::new(line, x + TOOLTIP_PADDING_X, current_y, TOOLTIP_SCALE)
                        .face(FontFace::Medium)
                        .color(style::text_primary(request.alpha)),
                );

                current_y += TOOLTIP_SCALE + TOOLTIP_LINE_SPACING;
            }
        });
    }
}

pub fn gui_scale(_width: f32, _height: f32) -> f32 {
    2.0
}

pub fn hovering(mouse_x: f32, mouse_y: f32, x: f32, y: f32, width: f32, height: f32) -> bool {
    mouse_x >= x && mouse_x <= x + width && mouse_y >= y && mouse_y <= y + height
}

pub fn split_lines(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();

    for paragraph in text.lines() {
        if paragraph.is_empty() {
            lines.push(String::new());
            continue;
        }

        let mut current = String::new();

        for word in paragraph.split_whitespace() {
            if current.is_empty() {
                current.push_str(word);
            } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
            }
        }

        if !current.is_empty() {
            lines.push(current);
        }
    }

    lines
}

pub fn fuzzy_match(query: &str, target: &str) -> bool {
    let query = query.to_lowercase();
    let target = target.to_lowercase();

    if target.contains(&query) {
        return true;
    }

    let mut chars = query.chars().peekable();

    for ch in target.chars() {
        if chars.peek() == Some(&ch) {
            chars.next();
        }
    }

    chars.peek().is_none()
}

pub fn truncate_text(
    canvas: &mut Canvas,
    text: &str,
    face: FontFace,
    size: f32,
    max_width: f32,
) -> String {
    if max_width <= 0.0 {
        return String::new();
    }

    if canvas.text_width(text, face, size) <= max_width {
        return text.to_owned();
    }

    let ellipsis = "...";
    let mut end = text.len();

    while end > 0 {
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }

        let candidate = format!("{}{ellipsis}", &text[..end]);

        if canvas.text_width(&candidate, face, size) <= max_width {
            return candidate;
        }

        end = end.saturating_sub(1);
    }

    ellipsis.to_owned()
}
