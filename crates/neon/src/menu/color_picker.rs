use neon_ui::Color;

use crate::{
    menu::{
        context::{GuiContext, POPUP_LAYER, PopupId, Row, hovering},
        style,
    },
    ui::{
        animation::{self, Animator, Ease},
        canvas::{Align, Canvas, Fill, Paint, Text},
        color::{Rgba, hsb, hsba_i, parse_hex, rgba, to_hsb},
        font::FontFace,
        icons,
        input::{Button, KeyEvent, MouseEvent, MouseState},
        text_box::TextBox,
        theme,
    },
};

const BUTTON_WIDTH: f32 = 18.0;
const BUTTON_HEIGHT: f32 = 9.5;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragMode {
    None,
    SaturationBrightness,
    Hue,
}

#[derive(Clone, Copy)]
struct Rect2 {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

pub struct StandalonePlacement {
    pub mouse: [f32; 2],
    pub button: [f32; 4],
    pub popup_x: f32,
    pub popup_bottom: f32,
}

struct PopupLayout {
    popup: Rect2,
    sb: Rect2,
    hue: Rect2,
    text: Rect2,
    copy: Rect2,
    paste: Rect2,
}

struct PopupButton {
    icon: &'static str,
    hover: Animator,
    feedback: Animator,
    timer: f32,
}

pub struct ColorEditor {
    open: Animator,
    hover: Animator,
    text_field: TextBox,
    copy_button: PopupButton,
    paste_button: PopupButton,
    opened: bool,
    button_hovered: bool,
    hue: f32,
    saturation: f32,
    brightness: f32,
    alpha: f32,
    anim_sb_x: f32,
    anim_sb_y: f32,
    anim_hue_x: f32,
    drag: DragMode,
    last_observed: Color,
    button_rect: Rect2,
    mouse: [f32; 2],
    render_alpha: f32,
    standalone: bool,
    standalone_x: f32,
    standalone_bottom: f32,
    viewport: [f32; 2],
}

impl Rect2 {
    fn contains(self, x: f32, y: f32) -> bool {
        hovering(x, y, self.x, self.y, self.w, self.h)
    }

    fn expanded(self, amount: f32) -> Self {
        Self {
            x: self.x - amount,
            y: self.y - amount,
            w: self.w + amount * 2.0,
            h: self.h + amount * 2.0,
        }
    }
}

impl PopupButton {
    fn new(icon: &'static str) -> Self {
        Self {
            icon,
            hover: Animator::new(100.0, Ease::QuadOut),
            feedback: Animator::new(160.0, Ease::QuadOut),
            timer: 0.0,
        }
    }

    fn render(
        &mut self,
        canvas: &mut Canvas,
        bounds: Rect2,
        mouse: [f32; 2],
        enabled: bool,
        opacity: f32,
        accent: Color,
    ) {
        self.timer = (self.timer - animation::delta() / 1000.0).max(0.0);

        let hovered = enabled && bounds.contains(mouse[0], mouse[1]);
        let hover = self.hover.set(hovered).update().get();
        let feedback = self.feedback.set(self.timer > 0.0).update().get();

        canvas.fill(
            Fill::rect(bounds.x, bounds.y, bounds.w, bounds.h)
                .radius(style::PILL_RADIUS)
                .color(style::surface_elevated(opacity).mix(style::surface_hover(opacity), hover)),
        );

        let center_x = bounds.x + bounds.w * 0.5;
        let icon_y = bounds.y + 3.5;
        let icon_color = style::text_secondary(opacity).mix(style::text_primary(opacity), hover);

        if feedback < 1.0 {
            canvas.text(
                Text::icon(
                    self.icon,
                    center_x,
                    icon_y + feedback * 2.0,
                    6.5 * (1.0 - feedback * 0.15),
                )
                .align(Align::Center)
                .color(icon_color.with_alpha(style::scale_alpha(
                    icon_color.alpha_i() as f32,
                    1.0 - feedback,
                ))),
            );
        }

        if feedback > 0.0 {
            canvas.text(
                Text::icon(
                    icons::CHECK,
                    center_x,
                    icon_y - (1.0 - feedback) * 2.0,
                    6.5 * (0.85 + feedback * 0.15),
                )
                .align(Align::Center)
                .color(accent.with_alpha(style::scale_alpha(255.0, opacity * feedback))),
            );
        }
    }

    fn trigger(&mut self) {
        self.timer = 0.8;
    }
}

impl ColorEditor {
    pub fn new(initial: Color) -> Self {
        let mut editor = Self {
            open: Animator::new(260.0, Ease::CubicOut),
            hover: Animator::new(100.0, Ease::QuadOut),
            text_field: TextBox::default(),
            copy_button: PopupButton::new(icons::COPY),
            paste_button: PopupButton::new(icons::CLIPBOARD_PASTE),
            opened: false,
            button_hovered: false,
            hue: 0.0,
            saturation: 1.0,
            brightness: 1.0,
            alpha: 1.0,
            anim_sb_x: -1.0,
            anim_sb_y: -1.0,
            anim_hue_x: -1.0,
            drag: DragMode::None,
            last_observed: initial,
            button_rect: Rect2 {
                x: 0.0,
                y: 0.0,
                w: BUTTON_WIDTH,
                h: BUTTON_HEIGHT,
            },
            mouse: [0.0; 2],
            render_alpha: 1.0,
            standalone: false,
            standalone_x: 0.0,
            standalone_bottom: 0.0,
            viewport: [960.0, 540.0],
        };

        editor.sync_from_color(initial);
        editor.sync_text(initial);
        editor
    }

    pub fn is_focused(&self) -> bool {
        self.opened && self.text_field.focused()
    }

    pub fn appeared(&mut self, current: Color) {
        self.drag = DragMode::None;
        self.sync_text(current);
    }

    pub fn close(&mut self) {
        self.opened = false;
        self.drag = DragMode::None;
        self.text_field.set_focused(false);
    }

    pub fn render_button_row(
        &mut self,
        canvas: &mut Canvas,
        ctx: &mut GuiContext,
        id: PopupId,
        row: Row,
        current: Color,
        on_change: &mut dyn FnMut(Color),
    ) {
        let Row {
            mouse,
            alpha,
            x,
            y,
            width,
            ..
        } = row;

        self.standalone = false;
        self.viewport = ctx.viewport;
        self.button_rect = Rect2 {
            x: x + width - BUTTON_WIDTH,
            y: y + 3.0,
            w: BUTTON_WIDTH,
            h: BUTTON_HEIGHT,
        };
        self.mouse = mouse;
        self.render_alpha = alpha.clamp(0.0, 1.0);

        if ctx.active_popup != Some(id) && self.opened {
            self.close();
        }

        if current != self.last_observed {
            self.sync_from_color(current);
            self.last_observed = current;

            if !self.text_field.focused() {
                self.sync_text(current);
            }
        }

        if width >= 155.0 {
            let hex = current.hex();

            canvas.text(
                Text::new(&hex, self.button_rect.x - 5.0, y + 7.5, 6.75)
                    .face(FontFace::Medium)
                    .align(Align::Right)
                    .color(style::text_muted(self.render_alpha)),
            );
        }

        self.draw_button(canvas, ctx, mouse, current, style::PILL_RADIUS);
        self.maybe_render_popup(canvas, ctx, id, current, on_change);
    }

    pub fn render_standalone_popup(
        &mut self,
        canvas: &mut Canvas,
        ctx: &mut GuiContext,
        id: PopupId,
        placement: StandalonePlacement,
        current: Color,
        on_change: &mut dyn FnMut(Color),
    ) -> bool {
        let StandalonePlacement {
            mouse,
            button: [x, y, w, h],
            popup_x,
            popup_bottom,
        } = placement;

        self.standalone = true;
        self.viewport = ctx.viewport;
        self.standalone_x = popup_x;
        self.standalone_bottom = popup_bottom;
        self.button_rect = Rect2 { x, y, w, h };
        self.mouse = mouse;
        self.render_alpha = 1.0;

        if ctx.active_popup != Some(id) && self.opened {
            self.close();
        }

        if current != self.last_observed {
            self.sync_from_color(current);
            self.last_observed = current;

            if !self.text_field.focused() {
                self.sync_text(current);
            }
        }

        self.button_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && self.button_rect.contains(mouse[0], mouse[1]);
        self.maybe_render_popup(canvas, ctx, id, current, on_change);

        self.opened
    }

    pub fn on_button_mouse(
        &mut self,
        event: &MouseEvent,
        ctx: &mut GuiContext,
        id: PopupId,
        current: Color,
    ) -> bool {
        if event.state == MouseState::Released {
            self.drag = DragMode::None;

            return false;
        }

        if !event.clicked(Button::Left) || !self.button_hovered {
            return false;
        }

        if self.opened {
            self.close();
            ctx.popup_bounds = None;
        } else {
            if self.standalone {
                self.sync_from_color(current);
                self.last_observed = current;
                self.sync_text(current);
            }

            self.opened = true;
            ctx.set_active_popup(id);
        }

        true
    }

    pub fn on_popup_mouse(
        &mut self,
        event: &MouseEvent,
        ctx: &mut GuiContext,
        current: Color,
        on_change: &mut dyn FnMut(Color),
    ) -> bool {
        if !self.opened {
            return false;
        }

        self.viewport = ctx.viewport;

        if event.state == MouseState::Released {
            let was_dragging = self.drag != DragMode::None;

            self.drag = DragMode::None;

            return was_dragging;
        }

        if event.state != MouseState::Click {
            return false;
        }

        if !event.clicked(Button::Left) {
            self.close();
            ctx.popup_bounds = None;

            return true;
        }

        let layout = self.layout();

        if layout.popup.contains(event.x, event.y) {
            if layout.sb.contains(event.x, event.y) {
                self.drag = DragMode::SaturationBrightness;
                self.text_field.set_focused(false);
                self.update_drag(event.x, event.y, &layout, current, on_change);

                return true;
            }

            if layout.hue.expanded(1.5).contains(event.x, event.y) {
                self.drag = DragMode::Hue;
                self.text_field.set_focused(false);
                self.update_drag(event.x, event.y, &layout, current, on_change);

                return true;
            }

            if layout.text.contains(event.x, event.y) {
                self.text_field.update(
                    [event.x, event.y],
                    layout.text.x,
                    layout.text.y,
                    layout.text.w,
                    layout.text.h,
                );
                self.text_field.clicked(Button::Left);

                return true;
            }

            if layout.copy.contains(event.x, event.y) {
                crate::ui::clipboard::copy(current.hex());
                self.copy_button.trigger();
                self.text_field.set_focused(false);

                return true;
            }

            if layout.paste.contains(event.x, event.y) {
                crate::ui::clipboard::request_paste();
                self.paste_button.trigger();
                self.text_field.set_focused(false);

                return true;
            }

            self.text_field.set_focused(false);

            return true;
        }

        if self.button_hovered {
            self.close();
            ctx.popup_bounds = None;

            return true;
        }

        self.close();
        ctx.popup_bounds = None;

        false
    }

    pub fn on_popup_key(&mut self, event: &KeyEvent, on_change: &mut dyn FnMut(Color)) -> bool {
        if !self.opened {
            return false;
        }

        if let KeyEvent::Paste(text) = event {
            return self.apply_pasted(text, on_change);
        }

        if !self.text_field.focused() {
            return false;
        }

        let before = self.text_field.value();
        let before_caret = self.text_field.caret();

        match event {
            KeyEvent::Key { key, modifiers } => {
                self.text_field.key_pressed(*key, *modifiers);
            }

            KeyEvent::Char(ch) => {
                self.text_field.char_typed(*ch);
            }

            KeyEvent::Paste(_) => {}
        }

        let value = self.text_field.value();

        if !valid_hex_prefix(&value) {
            self.text_field.set_value(&before);
            self.text_field.set_caret(before_caret);

            return true;
        }

        if let Some(color) = parse_hex(&value) {
            let color = color.with_alpha(255);

            on_change(color);
            self.sync_from_color(color);
            self.last_observed = color;
        }

        true
    }

    fn apply_pasted(&mut self, text: &str, on_change: &mut dyn FnMut(Color)) -> bool {
        let digits = text.trim().trim_start_matches('#');

        if !valid_hex_prefix(digits) {
            return false;
        }

        let Some(color) = parse_hex(&format!("#{digits}")) else {
            return false;
        };

        let color = color.with_alpha(255);

        on_change(color);
        self.sync_from_color(color);
        self.last_observed = color;
        self.sync_text(color);

        true
    }

    fn draw_button(
        &mut self,
        canvas: &mut Canvas,
        ctx: &GuiContext,
        mouse: [f32; 2],
        current: Color,
        radius: f32,
    ) {
        self.button_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && self.button_rect.expanded(2.0).contains(mouse[0], mouse[1]);

        let hover = self.hover.set(self.button_hovered).update().get();
        let open = self.open.set(self.opened).update().get();
        let mut fill = Fill::rect(
            self.button_rect.x,
            self.button_rect.y,
            self.button_rect.w,
            self.button_rect.h,
        )
        .radius(radius)
        .color(current.with_alpha(style::scale_alpha(
            current.alpha_i() as f32,
            self.render_alpha,
        )));

        if open > 0.01 || hover > 0.01 {
            let outline = Color::WHITE
                .with_alpha(style::scale_alpha(120.0 * hover, self.render_alpha))
                .mix(
                    ctx.accent
                        .with_alpha(style::scale_alpha(220.0, self.render_alpha)),
                    open,
                );

            fill = fill.outline(outline, 0.75);
        }

        canvas.fill(fill);
    }

    fn maybe_render_popup(
        &mut self,
        canvas: &mut Canvas,
        ctx: &mut GuiContext,
        id: PopupId,
        current: Color,
        on_change: &mut dyn FnMut(Color),
    ) {
        if ctx.active_popup != Some(id) {
            return;
        }

        let open = self.open.set(self.opened).update().get();

        if open <= 0.001 {
            if !self.opened {
                ctx.close_popup();
            }

            return;
        }

        let layout = self.layout();

        if self.opened {
            ctx.popup_bounds = Some([
                layout.popup.x,
                layout.popup.y,
                layout.popup.w,
                layout.popup.h,
            ]);
        }

        if self.drag != DragMode::None {
            self.update_drag(self.mouse[0], self.mouse[1], &layout, current, on_change);
        }

        let popup_opacity = open * self.render_alpha;
        let alpha = style::scale_alpha(255.0, popup_opacity);
        let accent = ctx.accent;
        let scale = 0.96 + 0.04 * open;
        let pivot_x = layout.popup.x + layout.popup.w * 0.5;
        let pivot_y = layout.popup.y + layout.popup.h * 0.5;

        canvas.on_layer(POPUP_LAYER, |canvas| {
            canvas.scaled_around(pivot_x, pivot_y, scale, |canvas| {
                canvas.fill(
                    Fill::rect(
                        layout.popup.x,
                        layout.popup.y,
                        layout.popup.w,
                        layout.popup.h,
                    )
                    .radius(style::CARD_RADIUS)
                    .color(style::popup_bg(popup_opacity))
                    .blur_alpha(if theme::blur_enabled() {
                        popup_opacity
                    } else {
                        0.0
                    })
                    .shadow(8.0, rgba(0, 0, 0, style::scale_alpha(180.0, popup_opacity))),
                );

                let pure_hue = hsb(self.hue, 1.0, 1.0);

                canvas.fill(
                    Fill::rect(layout.sb.x, layout.sb.y, layout.sb.w, layout.sb.h)
                        .radius(style::CONTROL_RADIUS)
                        .color(Color::WHITE.with_alpha(alpha))
                        .gradient(pure_hue.with_alpha(alpha))
                        .paint(Paint::Horizontal),
                );
                canvas.fill(
                    Fill::rect(layout.sb.x, layout.sb.y, layout.sb.w, layout.sb.h)
                        .radius(style::CONTROL_RADIUS)
                        .color(Color::TRANSPARENT)
                        .gradient(Color::BLACK.with_alpha(alpha))
                        .paint(Paint::Vertical),
                );

                let target_sb_x = layout.sb.x + self.saturation * layout.sb.w;
                let target_sb_y = layout.sb.y + (1.0 - self.brightness) * layout.sb.h;

                self.anim_sb_x = smooth(self.anim_sb_x, target_sb_x);
                self.anim_sb_y = smooth(self.anim_sb_y, target_sb_y);

                canvas.fill(
                    Fill::circle(self.anim_sb_x, self.anim_sb_y, 3.25)
                        .color(current.with_alpha(alpha))
                        .outline(Color::WHITE.with_alpha(alpha), 1.0)
                        .shadow(
                            2.5,
                            Color::BLACK.with_alpha(style::scale_alpha(160.0, popup_opacity)),
                        ),
                );

                canvas.fill(
                    Fill::rect(layout.hue.x, layout.hue.y, layout.hue.w, layout.hue.h)
                        .radius(3.5)
                        .color(Color::WHITE.with_alpha(alpha))
                        .paint(Paint::Hue),
                );

                let target_hue_x = layout.hue.x + self.hue * layout.hue.w;

                self.anim_hue_x = smooth(self.anim_hue_x, target_hue_x);

                canvas.fill(
                    Fill::rect(
                        self.anim_hue_x - 1.75,
                        layout.hue.y - 1.0,
                        3.5,
                        layout.hue.h + 2.0,
                    )
                    .radius(2.0)
                    .color(Color::WHITE.with_alpha(alpha))
                    .outline(
                        Color::BLACK.with_alpha(style::scale_alpha(90.0, popup_opacity)),
                        0.5,
                    ),
                );

                self.render_text_field(canvas, layout.text, popup_opacity, accent);

                canvas.text(
                    Text::icon(
                        icons::PIPETTE,
                        layout.text.x + 4.0,
                        layout.text.y + 3.75,
                        6.5,
                    )
                    .color(style::text_muted(popup_opacity)),
                );

                let enabled = self.opened && open >= 0.8;

                self.copy_button.render(
                    canvas,
                    layout.copy,
                    self.mouse,
                    enabled,
                    popup_opacity,
                    accent,
                );
                self.paste_button.render(
                    canvas,
                    layout.paste,
                    self.mouse,
                    enabled,
                    popup_opacity,
                    accent,
                );
            });
        });
    }

    fn render_text_field(
        &mut self,
        canvas: &mut Canvas,
        bounds: Rect2,
        opacity: f32,
        accent: Color,
    ) {
        self.text_field
            .update(self.mouse, bounds.x, bounds.y, bounds.w, bounds.h);

        let hover = if self.text_field.hovered() { 1.0 } else { 0.0 };
        let background =
            style::input_bg(opacity).mix(style::surface_elevated(opacity), hover * 0.6);
        let mut fill = Fill::rect(bounds.x, bounds.y, bounds.w, bounds.h)
            .radius(style::PILL_RADIUS)
            .color(background);

        if self.text_field.focused() {
            fill = fill.outline(accent.with_alpha(style::scale_alpha(170.0, opacity)), 0.75);
        }

        canvas.fill(fill);

        let value = self.text_field.value();
        let text_x = bounds.x + 13.5;
        let available = bounds.w - 16.0;
        let before = self.text_field.prefix(self.text_field.caret());
        let caret_width = canvas.text_width(&before, FontFace::Medium, 6.5);

        let shift = (caret_width - available + 1.0).max(0.0);
        let rendered_x = text_x - shift;

        canvas.scissor(
            bounds.x + 12.0,
            bounds.y,
            bounds.w - 14.0,
            bounds.h,
            |canvas| {
                if self.text_field.focused()
                    && let Some((start, end)) = self.text_field.selection_range()
                {
                    let start_x = rendered_x
                        + canvas.text_width(&self.text_field.prefix(start), FontFace::Medium, 6.5);
                    let end_x = rendered_x
                        + canvas.text_width(&self.text_field.prefix(end), FontFace::Medium, 6.5);

                    canvas.fill(
                        Fill::rect(start_x, bounds.y + 3.0, end_x - start_x, 8.0)
                            .color(accent.with_alpha(style::scale_alpha(95.0, opacity))),
                    );
                }

                canvas.text(
                    Text::new(&value, rendered_x, bounds.y + 4.5, 6.5)
                        .face(FontFace::Medium)
                        .color(style::text_primary(opacity)),
                );

                if self.text_field.focused() && (animation::millis() / 500).is_multiple_of(2) {
                    canvas.fill(
                        Fill::rect(rendered_x + caret_width, bounds.y + 3.5, 0.75, 7.0)
                            .color(style::text_primary(opacity)),
                    );
                }
            },
        );
    }

    fn update_drag(
        &mut self,
        x: f32,
        y: f32,
        layout: &PopupLayout,
        current: Color,
        on_change: &mut dyn FnMut(Color),
    ) {
        if !self.opened {
            self.drag = DragMode::None;

            return;
        }

        match self.drag {
            DragMode::SaturationBrightness => {
                self.saturation = ((x - layout.sb.x) / layout.sb.w).clamp(0.0, 1.0);
                self.brightness = (1.0 - (y - layout.sb.y) / layout.sb.h).clamp(0.0, 1.0);
                self.apply_hsba(current, on_change);
            }

            DragMode::Hue => {
                self.hue = ((x - layout.hue.x) / layout.hue.w).clamp(0.0, 1.0);
                self.apply_hsba(current, on_change);
            }

            DragMode::None => {}
        }
    }

    fn sync_from_color(&mut self, color: Color) {
        let [h, s, b] = to_hsb(color);

        if s > 0.001 && b > 0.001 {
            self.hue = h;
        }

        self.saturation = s;
        self.brightness = b;
        self.alpha = color.alpha_i() as f32 / 255.0;
    }

    fn apply_hsba(&mut self, current: Color, on_change: &mut dyn FnMut(Color)) {
        let color = hsba_i(
            (self.hue * 255.0).round() as i32,
            (self.saturation * 255.0).round() as i32,
            (self.brightness * 255.0).round() as i32,
            (self.alpha * 255.0).round() as i32,
        );

        if color != current {
            on_change(color);
            self.sync_text(color);
        }

        self.last_observed = color;
    }

    fn sync_text(&mut self, color: Color) {
        let hex = color.hex();

        self.text_field.set_value(&hex);
        self.text_field.set_caret(hex.len());
    }

    fn layout(&self) -> PopupLayout {
        const PADDING_H: f32 = 5.0;
        const PADDING_TOP: f32 = 5.0;
        const GAP_Y: f32 = 5.0;
        const SLIDER_HEIGHT: f32 = 7.0;
        const BOTTOM_ROW_HEIGHT: f32 = 14.0;

        let popup_width = 136.0;
        let content_width = popup_width - PADDING_H * 2.0;
        let sb_height = 82.0;
        let popup_height =
            PADDING_TOP + sb_height + GAP_Y + SLIDER_HEIGHT + GAP_Y + BOTTOM_ROW_HEIGHT + 5.0;
        let raw_x = if self.standalone {
            self.standalone_x
        } else {
            self.button_rect.x + self.button_rect.w - popup_width
        };
        let raw_y = if self.standalone {
            self.standalone_bottom - popup_height
        } else {
            let below = self.button_rect.y + self.button_rect.h + 4.0;

            if below + popup_height + 6.0 > self.viewport[1] {
                self.button_rect.y - popup_height - 4.0
            } else {
                below
            }
        };

        let popup = Rect2 {
            x: raw_x.clamp(6.0, (self.viewport[0] - popup_width - 6.0).max(6.0)),
            y: raw_y.clamp(6.0, (self.viewport[1] - popup_height - 6.0).max(6.0)),
            w: popup_width,
            h: popup_height,
        };
        let content_x = popup.x + PADDING_H;
        let mut current_y = popup.y + PADDING_TOP;

        let sb = Rect2 {
            x: content_x,
            y: current_y,
            w: content_width,
            h: sb_height,
        };

        current_y += sb_height + GAP_Y;

        let hue = Rect2 {
            x: content_x,
            y: current_y,
            w: content_width,
            h: SLIDER_HEIGHT,
        };

        current_y += SLIDER_HEIGHT + GAP_Y;

        const ACTION_GAP: f32 = 3.0;

        let paste_x = content_x + content_width - BOTTOM_ROW_HEIGHT;
        let copy_x = paste_x - BOTTOM_ROW_HEIGHT - ACTION_GAP;
        let text = Rect2 {
            x: content_x,
            y: current_y,
            w: copy_x - content_x - ACTION_GAP,
            h: BOTTOM_ROW_HEIGHT,
        };
        let copy = Rect2 {
            x: copy_x,
            y: current_y,
            w: BOTTOM_ROW_HEIGHT,
            h: BOTTOM_ROW_HEIGHT,
        };
        let paste = Rect2 {
            x: paste_x,
            y: current_y,
            w: BOTTOM_ROW_HEIGHT,
            h: BOTTOM_ROW_HEIGHT,
        };

        PopupLayout {
            popup,
            sb,
            hue,
            text,
            copy,
            paste,
        }
    }
}

fn smooth(current: f32, target: f32) -> f32 {
    if current <= 0.0 {
        return target;
    }

    let factor = 1.0 - (-animation::delta() / 15.0).exp();
    let result = current + (target - current) * factor;

    if (result - target).abs() < 0.05 {
        target
    } else {
        result
    }
}

fn valid_hex_prefix(value: &str) -> bool {
    let clean = value.strip_prefix('#').unwrap_or(value);

    clean.len() <= 6 && clean.chars().all(|ch| ch.is_ascii_hexdigit())
}
