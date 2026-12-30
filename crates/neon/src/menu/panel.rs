use crate::{
    feature::{self, Category},
    menu::{
        context::{GuiContext, PopupId, Row, hovering},
        feature::FeatureItem,
        style,
    },
    ui::{
        animation::{self, Animator},
        canvas::{Align, Canvas, Fill, Text},
        color::{Rgba, rgba},
        font::FontFace,
        input::{KeyEvent, MouseEvent, MouseState},
        theme,
    },
};

const BODY_PAD_Y: f32 = 3.0;

pub struct CategoryPanel {
    pub category: Category,
    pub category_index: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    updated_this_frame: bool,
    items: Vec<FeatureItem>,
    last_search: String,
    scroll_y: f32,
    target_scroll_y: f32,
    last_scroll_time: u64,
    scrollbar_anim: Animator,
}

impl CategoryPanel {
    pub fn new(category: Category, category_index: usize, x: f32, y: f32, width: f32) -> Self {
        let mut items = Vec::new();
        let entries = feature::entries();

        for (entry_index, entry) in entries.iter().enumerate() {
            if entry.metadata().category == category {
                let feature_index = items.len();

                items.push(FeatureItem::new(
                    entry_index,
                    category_index,
                    feature_index,
                    entry,
                ));
            }
        }

        let content_height: f32 =
            items.iter().map(FeatureItem::last_height).sum::<f32>() + BODY_PAD_Y * 2.0;

        Self {
            category,
            category_index,
            x,
            y,
            width,
            height: style::HEADER_HEIGHT + content_height,
            updated_this_frame: false,
            items,
            last_search: String::new(),
            scroll_y: 0.0,
            target_scroll_y: 0.0,
            last_scroll_time: 0,
            scrollbar_anim: Animator::linear(170.0),
        }
    }

    pub fn appeared(&mut self) {
        let entries = feature::entries();

        for item in &mut self.items {
            if let Some(entry) = entries.get(item.entry_index) {
                item.appeared(entry);
            }
        }
    }

    pub fn is_focused(&self) -> bool {
        self.items.iter().any(FeatureItem::is_focused)
    }

    pub fn reset_update_flag(&mut self) {
        self.updated_this_frame = false;
    }

    pub fn update_animation(&mut self, ctx: &GuiContext) {
        if ctx.search != self.last_search {
            self.last_search = ctx.search.clone();

            let entries = feature::entries();

            for item in &mut self.items {
                if let Some(entry) = entries.get(item.entry_index) {
                    item.apply_search(&self.last_search, entry);
                }
            }
        }

        if self.updated_this_frame {
            return;
        }

        self.updated_this_frame = true;

        let content = self.calculate_content_height(ctx.viewport[1]);

        self.height = (content + style::HEADER_HEIGHT).max(style::HEADER_HEIGHT);
    }

    pub fn render(&mut self, canvas: &mut Canvas, ctx: &mut GuiContext, mouse: [f32; 2]) {
        self.update_animation(ctx);
        self.render_chrome(canvas, ctx);
        self.render_content(canvas, ctx, mouse);
    }

    pub fn on_mouse(&mut self, event: &MouseEvent, ctx: &mut GuiContext) -> bool {
        if !hovering(
            event.x,
            event.y,
            self.x,
            self.y + style::HEADER_HEIGHT,
            self.width,
            self.height - style::HEADER_HEIGHT,
        ) {
            return false;
        }

        let entries = feature::entries();

        for item in &mut self.items {
            if let Some(entry) = entries.get(item.entry_index)
                && item.on_mouse(event, ctx, entry)
            {
                return true;
            }
        }

        if event.state == MouseState::Scroll {
            self.target_scroll_y -= event.scroll * 22.0;
            self.last_scroll_time = animation::millis();

            return true;
        }

        false
    }

    pub fn on_stateless_mouse(&mut self, event: &MouseEvent) {
        for item in &mut self.items {
            item.on_stateless_mouse(event);
        }
    }

    pub fn on_key(&mut self, event: &KeyEvent) {
        let entries = feature::entries();

        for item in &mut self.items {
            if let Some(entry) = entries.get(item.entry_index) {
                item.on_key(event, entry);
            }
        }
    }

    pub fn on_popup_mouse(
        &mut self,
        id: PopupId,
        event: &MouseEvent,
        ctx: &mut GuiContext,
    ) -> bool {
        let PopupId::Property { feature, .. } = id else {
            return false;
        };
        let entries = feature::entries();

        self.items.get_mut(feature).is_some_and(|item| {
            entries
                .get(item.entry_index)
                .is_some_and(|entry| item.on_popup_mouse(id, event, ctx, entry))
        })
    }

    pub fn on_popup_key(&mut self, id: PopupId, event: &KeyEvent) -> bool {
        let PopupId::Property { feature, .. } = id else {
            return false;
        };
        let entries = feature::entries();

        self.items.get_mut(feature).is_some_and(|item| {
            entries
                .get(item.entry_index)
                .is_some_and(|entry| item.on_popup_key(id, event, entry))
        })
    }

    pub fn close_popups(&mut self) {
        for item in &mut self.items {
            item.close_popups();
        }
    }

    fn render_chrome(&self, canvas: &mut Canvas, ctx: &GuiContext) {
        canvas.fill(
            Fill::rect(self.x, self.y, self.width, self.height)
                .radius(style::PANEL_RADIUS)
                .color(style::shell_bg(1.0))
                .blur(theme::blur_enabled())
                .shadow(theme::shadow_radius().max(10.0), rgba(0, 0, 0, 175)),
        );

        canvas.fill(
            Fill::rect(self.x, self.y, self.width, style::HEADER_HEIGHT)
                .radii(style::PANEL_RADIUS, style::PANEL_RADIUS, 0.0, 0.0)
                .color(style::header_bg(1.0)),
        );

        let badge_x = self.x + 5.0;
        let badge_y = self.y + 4.0;
        let badge_s = 13.0;

        canvas.fill(
            Fill::rect(badge_x, badge_y, badge_s, badge_s)
                .radius(style::PILL_RADIUS)
                .color(ctx.accent.with_alpha(42)),
        );
        canvas.text(
            Text::icon(
                self.category.icon(),
                badge_x + badge_s * 0.5,
                badge_y + 2.75,
                7.75,
            )
            .align(Align::Center)
            .color(ctx.accent),
        );

        canvas.text(
            Text::new(self.category.name(), self.x + 22.0, self.y + 7.5, 7.75)
                .face(FontFace::Semibold)
                .color(style::text_primary(1.0)),
        );

        canvas.fill(
            Fill::rect(
                self.x + 1.0,
                self.y + style::HEADER_HEIGHT,
                self.width - 2.0,
                0.5,
            )
            .color(style::divider(1.0)),
        );
    }

    fn render_content(&mut self, canvas: &mut Canvas, ctx: &mut GuiContext, mouse: [f32; 2]) {
        let list_x = self.x;
        let list_y = self.y + style::HEADER_HEIGHT + 0.5;
        let list_w = self.width;
        let list_h = (self.height - style::HEADER_HEIGHT - 0.5).max(0.0);
        let content_height: f32 =
            self.items.iter().map(FeatureItem::last_height).sum::<f32>() + BODY_PAD_Y * 2.0;

        let max_scroll = (content_height - list_h).max(0.0);

        self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_scroll);
        self.scroll_y +=
            (self.target_scroll_y - self.scroll_y) * (0.03 * animation::delta()).clamp(0.0, 1.0);

        let entries = feature::entries();

        canvas.scissor(list_x, list_y, list_w, list_h, |canvas| {
            let within = hovering(mouse[0], mouse[1], list_x, list_y, list_w, list_h);
            let view_top = list_y;
            let view_bottom = list_y + list_h;
            let mut cursor_y = list_y + BODY_PAD_Y - self.scroll_y;

            for item in &mut self.items {
                let last_h = item.last_height();

                if (cursor_y + last_h < view_top || cursor_y > view_bottom)
                    && item.can_skip_offscreen()
                {
                    cursor_y += last_h;

                    continue;
                }

                if let Some(entry) = entries.get(item.entry_index) {
                    let rendered_h = item.render(
                        canvas,
                        ctx,
                        entry,
                        Row {
                            mouse,
                            alpha: 1.0,
                            x: list_x,
                            y: cursor_y,
                            width: list_w,
                            label_reserve: 0.0,
                        },
                        17.0,
                        within,
                    );

                    cursor_y += rendered_h;
                }
            }
        });

        if max_scroll <= 0.0 {
            return;
        }

        let show_bar = animation::millis().saturating_sub(self.last_scroll_time) < 550;
        let bar_alpha = self.scrollbar_anim.set(show_bar).update().get();

        if bar_alpha <= 0.01 {
            return;
        }

        let ratio = list_h / (list_h + max_scroll);
        let bar_h = (list_h * ratio).max(12.0);
        let scroll_pct = self.scroll_y / max_scroll;

        let bar_y = list_y + 2.0 + scroll_pct * (list_h - bar_h - 4.0).max(0.0);

        canvas.fill(
            Fill::rect(list_x + list_w - 3.5, bar_y, 2.0, bar_h)
                .radius(1.0)
                .color(rgba(130, 138, 158, style::scale_alpha(160.0, bar_alpha))),
        );
    }

    fn calculate_content_height(&self, viewport_height: f32) -> f32 {
        let total: f32 =
            self.items.iter().map(FeatureItem::last_height).sum::<f32>() + BODY_PAD_Y * 2.0;
        let desired = style::HEADER_HEIGHT + total;
        let screen_max = viewport_height - self.y - 40.0;

        desired
            .min(340.0_f32.min(screen_max))
            .max(style::HEADER_HEIGHT)
            - style::HEADER_HEIGHT
    }
}
