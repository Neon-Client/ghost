use crate::{
    menu::{
        context::{GuiContext, Row, TooltipRequest, hovering, split_lines},
        style,
    },
    ui::{
        animation::{self, Animator, Ease},
        canvas::{Align, Canvas, Fill, Text},
        color::{Rgba, rgba},
        font::FontFace,
    },
};

const BADGE_GAP: f32 = 3.0;
const BADGE_RADIUS: f32 = 3.5;
pub(super) const BADGE_RESERVE: f32 = BADGE_GAP + BADGE_RADIUS * 2.0;

pub(super) struct DescriptionBadge {
    hover_start: Option<u64>,
    tooltip: Animator,
}

impl DescriptionBadge {
    pub(super) fn new() -> Self {
        Self {
            hover_start: None,
            tooltip: Animator::new(180.0, Ease::CircOut),
        }
    }

    pub(super) fn render(
        &mut self,
        canvas: &mut Canvas,
        ctx: &mut GuiContext,
        description: &'static str,
        row: Row,
        label_width: f32,
    ) {
        let Row {
            mouse, alpha, x, y, ..
        } = row;
        let cx = x + label_width + BADGE_GAP + BADGE_RADIUS;
        let cy = y + 2.65;

        let hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && hovering(
                mouse[0],
                mouse[1],
                x,
                y - 1.5,
                label_width + BADGE_RESERVE + 2.0,
                10.0,
            );

        if hovered {
            let now = animation::millis();

            match self.hover_start {
                None => self.hover_start = Some(now),

                Some(start) if now.saturating_sub(start) > 220 => {
                    self.tooltip.set(true);
                }

                _ => {}
            }
        } else {
            self.hover_start = None;
            self.tooltip.set(false);
        }

        let tooltip_anim = self.tooltip.update().get();

        if tooltip_anim > 0.0 {
            ctx.request_tooltip(TooltipRequest {
                lines: split_lines(description, 38),
                anchor_x: cx - BADGE_RADIUS,
                anchor_y: cy + BADGE_RADIUS + 3.0,
                centered: false,
                above: false,
                alpha: tooltip_anim,
            });
        }

        let accent = ctx.accent;
        let fill = if hovered {
            accent.with_alpha(style::scale_alpha(65.0, alpha))
        } else {
            rgba(50, 56, 74, style::scale_alpha(235.0, alpha))
        };
        let outline = if hovered {
            accent.with_alpha(style::scale_alpha(230.0, alpha))
        } else {
            rgba(255, 255, 255, style::scale_alpha(55.0, alpha))
        };
        let glyph = if hovered {
            style::text_primary(alpha)
        } else {
            style::text_secondary(alpha)
        };

        canvas.fill(
            Fill::circle(cx, cy, BADGE_RADIUS)
                .color(fill)
                .outline(outline, 0.5),
        );
        canvas.text(
            Text::new("?", cx, cy - 1.9, 5.25)
                .face(FontFace::Semibold)
                .align(Align::Center)
                .color(glyph),
        );
    }
}
