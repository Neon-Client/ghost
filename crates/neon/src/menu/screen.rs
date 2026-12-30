use neon_ui::{Color, Event, Key, Painter};
use parking_lot::Mutex;

use crate::{
    feature::{self, Category},
    menu::{
        CaptureTarget,
        account::OUTSIDE,
        capture_target,
        config_panel::ConfigPanel,
        context::{GuiContext, POPUP_LAYER, PopupId, gui_scale},
        dock::BottomDock,
        is_open, key,
        panel::CategoryPanel,
        style,
    },
    ui::{
        animation::{Animator, Ease},
        canvas::{Align, Canvas, Fill, Text},
        color::{Rgba, rgba},
        font::FontFace,
        icons,
        input::{Input, KeyEvent, MouseEvent, MouseState},
        theme,
    },
};

const PADDING: f32 = 12.0;
const SPACING: f32 = 10.0;

static SCREEN: Mutex<Option<ClickGui>> = Mutex::new(None);

enum Panel {
    Category(CategoryPanel),
    Config(ConfigPanel),
}

pub struct ClickGui {
    ctx: GuiContext,
    panels: Vec<Panel>,
    dock: BottomDock,
    appear: Animator,
    was_open: bool,
    closing: bool,
    mouse: [f32; 2],
}

impl Panel {
    fn appeared(&mut self) {
        match self {
            Self::Category(panel) => panel.appeared(),
            Self::Config(panel) => panel.appeared(),
        }
    }

    fn is_focused(&self) -> bool {
        match self {
            Self::Category(panel) => panel.is_focused(),
            Self::Config(panel) => panel.is_focused(),
        }
    }

    fn reset_update_flag(&mut self) {
        match self {
            Self::Category(panel) => panel.reset_update_flag(),
            Self::Config(panel) => panel.reset_update_flag(),
        }
    }

    fn update_animation(&mut self, ctx: &GuiContext) {
        match self {
            Self::Category(panel) => panel.update_animation(ctx),
            Self::Config(panel) => panel.update_animation(ctx),
        }
    }

    fn render(&mut self, canvas: &mut Canvas, ctx: &mut GuiContext, mouse: [f32; 2]) {
        match self {
            Self::Category(panel) => panel.render(canvas, ctx, mouse),
            Self::Config(panel) => panel.render(canvas, ctx, mouse),
        }
    }

    fn on_mouse(&mut self, event: &MouseEvent, ctx: &mut GuiContext) -> bool {
        match self {
            Self::Category(panel) => panel.on_mouse(event, ctx),
            Self::Config(panel) => panel.on_mouse(event, ctx),
        }
    }

    fn set_pos(&mut self, x: f32, y: f32) {
        match self {
            Self::Category(panel) => {
                panel.x = x;
                panel.y = y;
            }

            Self::Config(panel) => {
                panel.x = x;
                panel.y = y;
            }
        }
    }

    fn height(&self) -> f32 {
        match self {
            Self::Category(panel) => panel.height,
            Self::Config(panel) => panel.height,
        }
    }

    fn on_stateless_mouse(&mut self, event: &MouseEvent) {
        if let Self::Category(panel) = self {
            panel.on_stateless_mouse(event);
        }
    }

    fn on_key(&mut self, event: &KeyEvent) {
        match self {
            Self::Category(panel) => panel.on_key(event),
            Self::Config(panel) => panel.on_key(event),
        }
    }

    fn close_popups(&mut self) {
        if let Self::Category(panel) = self {
            panel.close_popups();
        }
    }

    fn as_category_mut(&mut self) -> Option<&mut CategoryPanel> {
        match self {
            Self::Category(panel) => Some(panel),
            Self::Config(_) => None,
        }
    }
}

impl ClickGui {
    fn new() -> Self {
        Self {
            ctx: GuiContext::new(),
            panels: Vec::new(),
            dock: BottomDock::new(),
            appear: Animator::new(240.0, Ease::CircOut),
            was_open: false,
            closing: false,
            mouse: OUTSIDE,
        }
    }

    fn init_panels(&mut self, viewport_width: f32) {
        self.panels.clear();

        let total_panels = Category::ALL.len() + 1;
        let max_cols = (((viewport_width - PADDING * 2.0 + SPACING)
            / (style::PANEL_WIDTH + SPACING))
            .floor() as usize)
            .clamp(1, total_panels);
        let row_width = max_cols as f32 * style::PANEL_WIDTH + (max_cols - 1) as f32 * SPACING;
        let start_x = ((viewport_width - row_width) * 0.5).max(PADDING);
        let mut col_y = vec![PADDING; max_cols];

        for (index, &category) in Category::ALL.iter().enumerate() {
            let col = index % max_cols;
            let x = start_x + col as f32 * (style::PANEL_WIDTH + SPACING);

            let panel = CategoryPanel::new(category, index, x, col_y[col], style::PANEL_WIDTH);

            col_y[col] += panel.height.max(style::HEADER_HEIGHT) + SPACING;
            self.panels.push(Panel::Category(panel));
        }

        let config_col = Category::ALL.len() % max_cols;
        let config_x = start_x + config_col as f32 * (style::PANEL_WIDTH + SPACING);

        let config_panel = ConfigPanel::new(config_x, col_y[config_col], style::PANEL_WIDTH);

        self.panels.push(Panel::Config(config_panel));
    }

    fn layout_panels(&mut self, viewport_width: f32) {
        let total_panels = self.panels.len();

        if total_panels == 0 {
            return;
        }

        let max_cols = (((viewport_width - PADDING * 2.0 + SPACING)
            / (style::PANEL_WIDTH + SPACING))
            .floor() as usize)
            .clamp(1, total_panels);
        let row_width = max_cols as f32 * style::PANEL_WIDTH + (max_cols - 1) as f32 * SPACING;
        let start_x = ((viewport_width - row_width) * 0.5).max(PADDING);
        let mut col_y = vec![PADDING; max_cols];

        for (index, panel) in self.panels.iter_mut().enumerate() {
            let col = index % max_cols;
            let x = start_x + col as f32 * (style::PANEL_WIDTH + SPACING);

            panel.set_pos(x, col_y[col]);
            col_y[col] += panel.height().max(style::HEADER_HEIGHT) + SPACING;
        }
    }

    fn on_open(&mut self, viewport_width: f32) {
        if self.panels.is_empty() {
            self.init_panels(viewport_width);
        }

        if self.closing {
            self.appear.value(0.0);
        }

        self.closing = false;

        for panel in &mut self.panels {
            panel.appeared();
        }

        self.dock.reset_search();
        self.ctx.search.clear();
    }

    fn on_close(&mut self) {
        if self.closing {
            return;
        }

        self.close_active_popup();
        self.dock.reset_search();
        self.dock.stop_hud_editing();
        self.dock.close_switcher();
        self.ctx.search.clear();
        self.closing = true;
    }

    fn close_active_popup(&mut self) {
        self.ctx.close_popup();
        self.dock.close_popup();

        for panel in &mut self.panels {
            panel.close_popups();
        }
    }

    fn typing(&self) -> bool {
        self.dock.is_focused() || self.panels.iter().any(Panel::is_focused)
    }

    fn show(&mut self, painter: Painter<'_>, events: &[Event]) {
        let screen = painter.clip_rect();
        let scale = gui_scale(screen.width(), screen.height());

        let viewport = [screen.width() / scale, screen.height() / scale];
        let open_now = is_open();

        if open_now && !self.was_open {
            self.on_open(viewport[0]);
        } else if !open_now && self.was_open {
            self.on_close();
        }

        self.was_open = open_now;

        let anim = self.appear.set(!self.closing && open_now).update().get();

        if (!open_now || self.closing) && anim <= 0.02 {
            self.closing = false;

            return;
        }

        self.ctx.accent = theme::accent();
        self.ctx.viewport = viewport;

        let input = Input::collect(events, self.mouse, scale);

        self.mouse = input.mouse;

        if open_now && !self.closing {
            for event in &input.mouse_events {
                self.handle_mouse(event);
            }

            for event in &input.key_events {
                self.handle_key(event);
            }
        }

        self.ctx.search = self.dock.search_value();

        let mut canvas = Canvas::new(painter, scale, theme::classic_gradient());

        canvas.fill(
            Fill::rect(0.0, 0.0, viewport[0], viewport[1])
                .color(Color::BLACK.with_alpha(style::scale_alpha(45.0, anim))),
        );

        let zoom = 0.96 + 0.04 * anim;

        canvas.set_opacity(anim);
        canvas.zoom(zoom);
        self.ctx.popup_bounds = None;

        self.layout_panels(viewport[0]);

        let menu_mouse = if self.dock.is_switcher_open() {
            OUTSIDE
        } else {
            self.mouse
        };

        if self.dock.is_editing_hud() {
            self.dock
                .render_hud_editor(&mut canvas, self.ctx.accent, menu_mouse, viewport);
        } else {
            for panel in &mut self.panels {
                panel.reset_update_flag();
                panel.update_animation(&self.ctx);
                panel.render(&mut canvas, &mut self.ctx, menu_mouse);
            }
        }

        self.dock
            .render(&mut canvas, &mut self.ctx, menu_mouse, viewport);

        self.dock
            .render_switcher(&mut canvas, self.ctx.accent, self.mouse, viewport);

        if let Some(target) = capture_target() {
            render_bind_overlay(&mut canvas, target, viewport, self.ctx.accent);
        }

        self.ctx.render_tooltip(&mut canvas);
        canvas.finish();
    }

    fn handle_mouse(&mut self, event: &MouseEvent) {
        if capture_target().is_some() {
            return;
        }

        if self.dock.is_switcher_open() {
            self.dock.on_switcher_mouse(event);

            return;
        }

        if let Some(popup_id) = self.ctx.active_popup {
            let handled = match popup_id {
                PopupId::DockAccent => self.dock.on_popup_mouse(event, &mut self.ctx),
                PopupId::Property { category, .. } => self
                    .panels
                    .iter_mut()
                    .filter_map(Panel::as_category_mut)
                    .find(|panel| panel.category_index == category)
                    .is_some_and(|panel| panel.on_popup_mouse(popup_id, event, &mut self.ctx)),
            };

            if handled || event.state == MouseState::Scroll {
                return;
            }
        }

        if self.dock.on_mouse(event, &mut self.ctx) {
            return;
        }

        if self.dock.is_editing_hud() {
            self.dock.on_hud_mouse(event);

            return;
        }

        for panel in self.panels.iter_mut().rev() {
            panel.on_stateless_mouse(event);
        }

        for panel in self.panels.iter_mut().rev() {
            if panel.on_mouse(event, &mut self.ctx) {
                break;
            }
        }
    }

    fn handle_key(&mut self, event: &KeyEvent) {
        if capture_target().is_some() {
            return;
        }

        if self.dock.is_switcher_open() {
            self.dock.on_switcher_key(event);

            return;
        }

        if let Some(popup_id) = self.ctx.active_popup {
            if matches!(
                event,
                KeyEvent::Key {
                    key: Key::Escape,
                    ..
                }
            ) {
                self.close_active_popup();

                return;
            }

            let handled = match popup_id {
                PopupId::DockAccent => self.dock.on_popup_key(event),
                PopupId::Property { category, .. } => self
                    .panels
                    .iter_mut()
                    .filter_map(Panel::as_category_mut)
                    .find(|panel| panel.category_index == category)
                    .is_some_and(|panel| panel.on_popup_key(popup_id, event)),
            };

            if handled {
                return;
            }
        }

        if let KeyEvent::Key {
            key: Key::F,
            modifiers,
        } = event
            && modifiers.ctrl
        {
            self.dock.focus_search();

            return;
        }

        if self.dock.on_key(event) {
            self.ctx.search = self.dock.search_value();

            return;
        }

        for panel in self.panels.iter_mut().rev() {
            panel.on_key(event);
        }
    }
}

pub fn show(painter: Painter<'_>, events: &[Event]) {
    let mut guard = SCREEN.lock();

    let gui = guard.get_or_insert_with(ClickGui::new);

    gui.show(painter, events);
}

pub fn wants_text() -> bool {
    SCREEN.lock().as_ref().is_some_and(ClickGui::typing)
}

fn render_bind_overlay(
    canvas: &mut Canvas,
    target: CaptureTarget,
    viewport: [f32; 2],
    accent: Color,
) {
    let (title, hint, current_bind) = match target {
        CaptureTarget::Bind(feature_name) => {
            let current = feature::entries()
                .iter()
                .find(|entry| entry.metadata().name == feature_name)
                .and_then(|entry| entry.bind())
                .map_or("None", |key| key.label());

            (
                format!("Bind {feature_name}"),
                "Press any key to assign, or ESC to unbind",
                current,
            )
        }

        CaptureTarget::MenuKey => (
            "Menu Keybind".to_owned(),
            "Press any key to set menu toggle, or ESC to cancel",
            key().label(),
        ),
    };

    canvas.on_layer(POPUP_LAYER, |canvas| {
        canvas.reset_zoom();
        canvas.fill(
            Fill::rect(0.0, 0.0, viewport[0], viewport[1]).color(Color::BLACK.with_alpha(150)),
        );

        let card_w = 216.0;
        let card_h = 84.0;
        let card_x = (viewport[0] - card_w) * 0.5;
        let card_y = (viewport[1] - card_h) * 0.5;
        let cx = viewport[0] * 0.5;

        canvas.fill(
            Fill::rect(card_x, card_y, card_w, card_h)
                .radius(style::PANEL_RADIUS)
                .color(style::popup_bg(1.0))
                .blur(theme::blur_enabled())
                .shadow(14.0, rgba(0, 0, 0, 210)),
        );

        canvas.text(
            Text::icon(icons::KEYBOARD, cx, card_y + 12.0, 13.0)
                .align(Align::Center)
                .color(accent),
        );
        canvas.text(
            Text::new(&title, cx, card_y + 30.0, 9.5)
                .face(FontFace::Semibold)
                .align(Align::Center)
                .color(style::text_primary(1.0)),
        );
        canvas.text(
            Text::new(hint, cx, card_y + 44.0, 7.25)
                .face(FontFace::Regular)
                .align(Align::Center)
                .color(style::text_secondary(1.0)),
        );

        let badge = format!("Current: {current_bind}");
        let badge_w = canvas.text_width(&badge, FontFace::Medium, 7.0) + 14.0;
        let badge_h = 15.0;

        canvas.fill(
            Fill::rect(cx - badge_w * 0.5, card_y + 58.0, badge_w, badge_h)
                .radius(style::PILL_RADIUS)
                .color(accent.with_alpha(28)),
        );
        canvas.text(
            Text::new(&badge, cx, card_y + 62.5, 7.0)
                .face(FontFace::Medium)
                .align(Align::Center)
                .color(accent),
        );
    });
}
