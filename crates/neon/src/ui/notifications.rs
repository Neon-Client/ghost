use neon_ui::{Color, Painter};
use parking_lot::Mutex;

use crate::{
    menu,
    ui::{
        animation::{self, Animator, Ease},
        canvas::{Align, Canvas, Fill, Text},
        color::{Rgba, rgb, rgba},
        font::FontFace,
        icons, theme,
    },
};

const DEFAULT_SECONDS: f32 = 3.5;

static NOTIFICATIONS: Mutex<NotificationManager> = Mutex::new(NotificationManager::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationKind {
    Info,
    Success,
    Error,
}

struct Notification {
    title: String,
    message: String,
    kind: NotificationKind,
    duration_ms: u64,
    started_at: Option<u64>,
    slide: Animator,
    y: f32,
}

struct NotificationManager {
    items: Vec<Notification>,
}

impl NotificationKind {
    fn color(self) -> Color {
        match self {
            Self::Info => theme::accent(),
            Self::Success => rgb(78, 214, 128),
            Self::Error => rgb(242, 92, 92),
        }
    }

    fn icon(self) -> Option<&'static str> {
        match self {
            Self::Info => None,
            Self::Success => Some(icons::CHECK),
            Self::Error => Some(icons::X),
        }
    }
}

impl NotificationManager {
    const fn new() -> Self {
        Self { items: Vec::new() }
    }

    fn push(&mut self, title: String, message: String, kind: NotificationKind, duration_ms: u64) {
        self.items.push(Notification {
            title,
            message,
            kind,
            duration_ms,
            started_at: None,
            slide: Animator::new(300.0, Ease::CircOut),
            y: -1.0,
        });
    }

    fn render(&mut self, painter: Painter<'_>) {
        if self.items.is_empty() {
            return;
        }

        let screen = painter.clip_rect();
        let scale = menu::gui_scale(screen.width(), screen.height());

        const MARGIN: f32 = 10.0;

        let viewport = [screen.width() / scale, screen.height() / scale];
        let now = animation::millis();
        let mut canvas = Canvas::new(painter, scale, theme::classic_gradient());
        let mut cursor_y = viewport[1] - MARGIN;

        for item in self.items.iter_mut().rev() {
            let started = *item.started_at.get_or_insert(now);
            let elapsed = now.saturating_sub(started);
            let active = elapsed < item.duration_ms;
            let slide = item
                .slide
                .set(active)
                .advance(animation::delta().min(1000.0 / 30.0))
                .get();

            if !active && slide <= 0.01 {
                continue;
            }

            let title_w = canvas.text_width(&item.title, FontFace::Semibold, 7.75);
            let msg_w = canvas.text_width(&item.message, FontFace::Medium, 6.75);

            const PAD: f32 = 4.5;
            const ICON_BOX: f32 = 16.0;
            const ICON_GAP: f32 = 5.5;
            const CARD_HEIGHT: f32 = 30.0;

            let text_w = title_w.max(msg_w);
            let card_w = (PAD * 2.0 + ICON_BOX + ICON_GAP + text_w + 2.0).clamp(92.0, 220.0);
            let target_y = cursor_y - CARD_HEIGHT;

            item.y = animation::smooth(item.y, target_y, 70.0);
            cursor_y -= (CARD_HEIGHT + 5.0) * slide;

            let target_x = viewport[0] - MARGIN - card_w;
            let x = target_x + (1.0 - slide) * (card_w + MARGIN + 8.0);
            let y = item.y;
            let kind_color = item.kind.color();
            let bg_alpha =
                (if theme::blur_enabled() { 222.0 } else { 248.0 } * slide).round() as i32;
            let shadow_alpha = (175.0 * slide).round() as i32;
            let text_alpha = (255.0 * slide).round() as i32;

            canvas.fill(
                Fill::rect(x, y, card_w, CARD_HEIGHT)
                    .radius(7.0)
                    .color(rgba(19, 21, 28, bg_alpha))
                    .blur_alpha(if theme::blur_enabled() { slide } else { 0.0 })
                    .shadow(
                        theme::shadow_radius().max(10.0),
                        rgba(0, 0, 0, shadow_alpha),
                    ),
            );

            let icon_x = x + PAD;
            let icon_y = y + PAD;

            canvas.fill(
                Fill::rect(icon_x, icon_y, ICON_BOX, ICON_BOX)
                    .radius(4.0)
                    .color(kind_color.with_alpha((42.0 * slide).round() as i32)),
            );

            if let Some(icon) = item.kind.icon() {
                canvas.text(
                    Text::icon(icon, icon_x + ICON_BOX * 0.5, icon_y + 4.0, 8.0)
                        .align(Align::Center)
                        .color(kind_color.with_alpha(text_alpha)),
                );
            } else {
                let logo_size = 9.0;
                let logo_off = (ICON_BOX - logo_size) * 0.5;

                canvas.logo(
                    icon_x + logo_off,
                    icon_y + logo_off,
                    logo_size,
                    Some(kind_color.with_alpha(text_alpha)),
                );
            }

            let text_x = icon_x + ICON_BOX + ICON_GAP;
            let max_text_w = (x + card_w - PAD - text_x).max(0.0);

            canvas.scissor(text_x, icon_y, max_text_w, ICON_BOX, |canvas| {
                canvas.text(
                    Text::new(&item.title, text_x, icon_y + 1.0, 7.75)
                        .face(FontFace::Semibold)
                        .color(rgba(248, 250, 255, text_alpha)),
                );

                if !item.message.is_empty() {
                    canvas.text(
                        Text::new(&item.message, text_x, icon_y + 9.5, 6.75)
                            .face(FontFace::Medium)
                            .color(rgba(176, 184, 200, text_alpha)),
                    );
                }
            });

            let remaining = if item.duration_ms == 0 {
                0.0
            } else {
                (1.0 - elapsed as f32 / item.duration_ms as f32).clamp(0.0, 1.0)
            };
            let bar_x = x + PAD;
            let bar_w_full = (card_w - PAD * 2.0).max(0.0);
            let bar_y = icon_y + ICON_BOX + 3.5;

            const BAR_HEIGHT: f32 = 1.5;

            canvas.fill(
                Fill::rect(bar_x, bar_y, bar_w_full, BAR_HEIGHT)
                    .radius(BAR_HEIGHT * 0.5)
                    .color(rgba(44, 49, 63, (220.0 * slide).round() as i32)),
            );

            let bar_w = bar_w_full * remaining;

            if bar_w > 0.5 {
                canvas.fill(
                    Fill::rect(bar_x, bar_y, bar_w, BAR_HEIGHT)
                        .radius(BAR_HEIGHT * 0.5)
                        .color(kind_color.with_alpha((235.0 * slide).round() as i32)),
                );
            }
        }

        self.items.retain(|item| {
            let Some(started) = item.started_at else {
                return true;
            };
            let elapsed = now.saturating_sub(started);

            elapsed < item.duration_ms || item.slide.get() > 0.01
        });

        canvas.finish();
    }
}

pub fn push(
    title: impl Into<String>,
    message: impl Into<String>,
    kind: NotificationKind,
    seconds: f32,
) {
    NOTIFICATIONS.lock().push(
        title.into(),
        message.into(),
        kind,
        (seconds.max(0.0) * 1000.0).round() as u64,
    );
}

pub fn success(title: impl Into<String>, message: impl Into<String>) {
    push(title, message, NotificationKind::Success, DEFAULT_SECONDS);
}

pub fn error(title: impl Into<String>, message: impl Into<String>) {
    push(title, message, NotificationKind::Error, DEFAULT_SECONDS);
}

pub fn render(painter: Painter<'_>) {
    NOTIFICATIONS.lock().render(painter);
}
