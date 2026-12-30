use neon_ui::Key;

use crate::{
    config,
    menu::{
        context::{GuiContext, hovering, truncate_text},
        style,
    },
    ui::{
        animation::{self, Animator, Ease},
        canvas::{Align, Canvas, Fill, Text},
        color::{Rgba, rgba},
        font::FontFace,
        icons,
        input::{Button, KeyEvent, MouseEvent, MouseState},
        notifications,
        text_box::TextBox,
        theme,
    },
};

const INPUT_ROW_HEIGHT: f32 = 22.0;
const ROW_HEIGHT: f32 = 17.0;
const ROW_GAP: f32 = 1.5;
const EMPTY_HEIGHT: f32 = 20.0;
const ACTION_SIZE: f32 = 12.5;
const ADD_BTN_SIZE: f32 = 14.0;

pub struct ConfigPanel {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    updated_this_frame: bool,
    profiles: Vec<String>,
    active_profile: Option<String>,
    name_input: TextBox,
    input_focus: Animator,
    last_blink: u64,
    show_caret: bool,
    scroll_y: f32,
    target_scroll_y: f32,
    last_scroll_time: u64,
    scrollbar_anim: Animator,
}

impl ConfigPanel {
    pub fn new(x: f32, y: f32, width: f32) -> Self {
        let mut panel = Self {
            x,
            y,
            width,
            height: style::HEADER_HEIGHT + INPUT_ROW_HEIGHT + EMPTY_HEIGHT,
            updated_this_frame: false,
            profiles: Vec::new(),
            active_profile: None,
            name_input: TextBox::default(),
            input_focus: Animator::new(150.0, Ease::QuadOut),
            last_blink: 0,
            show_caret: false,
            scroll_y: 0.0,
            target_scroll_y: 0.0,
            last_scroll_time: 0,
            scrollbar_anim: Animator::linear(170.0),
        };

        panel.refresh();
        panel.height = style::HEADER_HEIGHT + panel.raw_content_height("");

        panel
    }

    pub fn appeared(&mut self) {
        self.refresh();
        self.name_input.set_focused(false);
    }

    pub fn is_focused(&self) -> bool {
        self.name_input.focused()
    }

    pub fn reset_update_flag(&mut self) {
        self.updated_this_frame = false;
    }

    pub fn update_animation(&mut self, ctx: &GuiContext) {
        if self.updated_this_frame {
            return;
        }

        self.updated_this_frame = true;

        let content = self.calculate_content_height(ctx.viewport[1], &ctx.search);

        self.height = (content + style::HEADER_HEIGHT).max(style::HEADER_HEIGHT);
    }

    pub fn render(&mut self, canvas: &mut Canvas, ctx: &mut GuiContext, mouse: [f32; 2]) {
        self.update_animation(ctx);
        self.render_chrome(canvas, ctx);
        self.render_content(canvas, ctx, mouse);
    }

    pub fn on_mouse(&mut self, event: &MouseEvent, ctx: &mut GuiContext) -> bool {
        let inside_body = hovering(
            event.x,
            event.y,
            self.x,
            self.y + style::HEADER_HEIGHT,
            self.width,
            self.height - style::HEADER_HEIGHT,
        );

        if !inside_body {
            if event.clicked(Button::Left) {
                self.name_input.set_focused(false);
            }

            return false;
        }

        let input_y = self.y + style::HEADER_HEIGHT + 0.5;
        let [box_x, box_y, box_w, box_h] = self.input_box_rect(input_y);
        let [add_x, add_y, add_w, add_h] = self.add_button_rect(input_y);

        if event.clicked(Button::Left) {
            if hovering(event.x, event.y, add_x, add_y, add_w, add_h) {
                self.create_profile();

                return true;
            }

            if hovering(event.x, event.y, box_x, box_y, box_w, box_h) {
                self.name_input
                    .update([event.x, event.y], box_x, box_y, box_w, box_h);
                self.name_input.clicked(Button::Left);

                return true;
            }

            self.name_input.set_focused(false);

            let list_y = input_y + INPUT_ROW_HEIGHT;
            let list_h = (self.height - style::HEADER_HEIGHT - 0.5 - INPUT_ROW_HEIGHT).max(0.0);

            if hovering(event.x, event.y, self.x, list_y, self.width, list_h) {
                let filtered = self.filtered_profiles(&ctx.search);
                let mut cursor_y = list_y + 3.0 - self.scroll_y;

                for name in filtered {
                    if hovering(
                        event.x,
                        event.y,
                        self.x + 4.0,
                        cursor_y,
                        self.width - 8.0,
                        ROW_HEIGHT,
                    ) {
                        let [save_x, save_y, del_x, del_y] = self.row_action_rects(cursor_y);

                        if hovering(event.x, event.y, del_x, del_y, ACTION_SIZE, ACTION_SIZE) {
                            self.delete_profile(&name);
                        } else if hovering(
                            event.x,
                            event.y,
                            save_x,
                            save_y,
                            ACTION_SIZE,
                            ACTION_SIZE,
                        ) {
                            self.save_profile(&name);
                        } else {
                            self.load_profile(&name);
                        }

                        return true;
                    }

                    cursor_y += ROW_HEIGHT + ROW_GAP;
                }
            }

            return true;
        }

        if event.state == MouseState::Scroll {
            self.target_scroll_y -= event.scroll * 22.0;
            self.last_scroll_time = animation::millis();

            return true;
        }

        false
    }

    pub fn on_key(&mut self, event: &KeyEvent) {
        if !self.name_input.focused() {
            return;
        }

        match event {
            KeyEvent::Key {
                key: Key::Enter, ..
            } => {
                self.create_profile();
            }

            KeyEvent::Key {
                key: Key::Escape, ..
            } => {
                self.name_input.set_focused(false);
            }

            KeyEvent::Key { key, modifiers } => {
                self.name_input.key_pressed(*key, *modifiers);
            }

            KeyEvent::Char(ch) => {
                self.name_input.char_typed(*ch);
            }

            KeyEvent::Paste(text) => {
                self.name_input.paste(text);
            }
        }
    }

    fn refresh(&mut self) {
        match config::profiles() {
            Ok(names) => self.profiles = names,

            Err(error) => {
                log::error!("Cannot list config profiles: {error} ({error:?})");
            }
        }
    }

    fn create_profile(&mut self) {
        let name = self.name_input.value();
        let trimmed = name.trim();

        if trimmed.is_empty() {
            notifications::error("Invalid Name", "Enter a config name first");

            return;
        }

        match config::save_profile(trimmed) {
            Ok(()) => {
                let saved = trimmed.to_owned();

                self.active_profile = Some(saved.clone());
                self.name_input.clear();
                self.name_input.set_focused(false);
                self.refresh();
                notifications::success("Config Saved", format!("Saved '{saved}'"));
            }

            Err(error) => {
                notifications::error("Save Failed", error.to_string());
            }
        }
    }

    fn save_profile(&mut self, name: &str) {
        match config::save_profile(name) {
            Ok(()) => {
                self.active_profile = Some(name.to_owned());
                notifications::success("Config Saved", format!("Updated '{name}'"));
            }

            Err(error) => {
                notifications::error("Save Failed", error.to_string());
            }
        }
    }

    fn load_profile(&mut self, name: &str) {
        match config::load_profile(name) {
            Ok(()) => {
                self.active_profile = Some(name.to_owned());
                config::save();
                notifications::success("Config Loaded", format!("Loaded '{name}'"));
            }

            Err(error) => {
                notifications::error("Load Failed", error.to_string());
            }
        }
    }

    fn delete_profile(&mut self, name: &str) {
        match config::delete_profile(name) {
            Ok(()) => {
                if self.active_profile.as_deref() == Some(name) {
                    self.active_profile = None;
                }

                self.refresh();
                notifications::success("Config Deleted", format!("Deleted '{name}'"));
            }

            Err(error) => {
                notifications::error("Delete Failed", error.to_string());
            }
        }
    }

    fn filtered_profiles(&self, search: &str) -> Vec<String> {
        let query = search.trim().to_lowercase();

        if query.is_empty() {
            return self.profiles.clone();
        }

        self.profiles
            .iter()
            .filter(|name| name.to_lowercase().contains(&query))
            .cloned()
            .collect()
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
            Text::icon(icons::FOLDER, badge_x + badge_s * 0.5, badge_y + 2.75, 7.75)
                .align(Align::Center)
                .color(ctx.accent),
        );

        canvas.text(
            Text::new("Configs", self.x + 22.0, self.y + 7.5, 7.75)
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

    fn render_content(&mut self, canvas: &mut Canvas, ctx: &GuiContext, mouse: [f32; 2]) {
        let body_x = self.x;
        let body_y = self.y + style::HEADER_HEIGHT + 0.5;
        let body_w = self.width;
        let body_h = (self.height - style::HEADER_HEIGHT - 0.5).max(0.0);

        canvas.scissor(body_x, body_y, body_w, body_h, |canvas| {
            self.render_input_row(canvas, ctx, mouse, body_y);

            let list_y = body_y + INPUT_ROW_HEIGHT;
            let list_h = (body_h - INPUT_ROW_HEIGHT).max(0.0);
            let filtered = self.filtered_profiles(&ctx.search);
            let list_content_h = if filtered.is_empty() {
                EMPTY_HEIGHT
            } else {
                filtered.len() as f32 * (ROW_HEIGHT + ROW_GAP) + 4.0
            };

            let max_scroll = (list_content_h - list_h).max(0.0);

            self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_scroll);
            self.scroll_y += (self.target_scroll_y - self.scroll_y)
                * (0.03 * animation::delta()).clamp(0.0, 1.0);

            canvas.scissor(body_x, list_y, body_w, list_h, |canvas| {
                if filtered.is_empty() {
                    let text_y = list_y + (list_h - 7.0) * 0.5;

                    canvas.text(
                        Text::new("No configs saved", body_x + body_w * 0.5, text_y, 7.25)
                            .face(FontFace::Medium)
                            .align(Align::Center)
                            .color(style::text_muted(0.9)),
                    );

                    return;
                }

                let within = !ctx.is_popup_blocking(mouse[0], mouse[1])
                    && hovering(mouse[0], mouse[1], body_x, list_y, body_w, list_h);
                let mut cursor_y = list_y + 3.0 - self.scroll_y;

                for name in &filtered {
                    let row_x = body_x + 4.0;
                    let row_w = body_w - 8.0;

                    let row_hovered =
                        within && hovering(mouse[0], mouse[1], row_x, cursor_y, row_w, ROW_HEIGHT);
                    let active = self.active_profile.as_deref() == Some(name.as_str());

                    if active || row_hovered {
                        canvas.fill(
                            Fill::rect(row_x, cursor_y, row_w, ROW_HEIGHT)
                                .radius(style::CONTROL_RADIUS)
                                .color(if active {
                                    ctx.accent.with_alpha(if row_hovered { 32 } else { 22 })
                                } else {
                                    rgba(255, 255, 255, 14)
                                }),
                        );
                    }

                    let [save_x, save_y, del_x, del_y] = self.row_action_rects(cursor_y);

                    let save_hovered = within
                        && hovering(mouse[0], mouse[1], save_x, save_y, ACTION_SIZE, ACTION_SIZE);
                    let del_hovered = within
                        && hovering(mouse[0], mouse[1], del_x, del_y, ACTION_SIZE, ACTION_SIZE);
                    let name_x = row_x + 5.5;
                    let name_max_w = (save_x - name_x - 4.0).max(0.0);
                    let display = truncate_text(canvas, name, FontFace::Medium, 7.25, name_max_w);

                    canvas.text(
                        Text::new(&display, name_x, cursor_y + 5.75, 7.25)
                            .face(if active {
                                FontFace::Semibold
                            } else {
                                FontFace::Medium
                            })
                            .color(if active || row_hovered {
                                style::text_primary(1.0)
                            } else {
                                style::text_secondary(1.0)
                            }),
                    );

                    canvas.fill(
                        Fill::rect(save_x, save_y, ACTION_SIZE, ACTION_SIZE)
                            .radius(3.0)
                            .color(if save_hovered {
                                ctx.accent.with_alpha(52)
                            } else {
                                style::surface_elevated(0.95)
                            }),
                    );

                    canvas.text(
                        Text::icon(icons::SAVE, save_x + ACTION_SIZE * 0.5, save_y + 2.5, 7.0)
                            .align(Align::Center)
                            .color(if save_hovered {
                                ctx.accent
                            } else {
                                style::text_secondary(1.0)
                            }),
                    );

                    canvas.fill(
                        Fill::rect(del_x, del_y, ACTION_SIZE, ACTION_SIZE)
                            .radius(3.0)
                            .color(if del_hovered {
                                style::danger(0.42)
                            } else {
                                style::danger(0.2)
                            }),
                    );

                    canvas.text(
                        Text::icon(icons::TRASH_2, del_x + ACTION_SIZE * 0.5, del_y + 2.5, 7.0)
                            .align(Align::Center)
                            .color(style::danger(if del_hovered { 1.0 } else { 0.9 })),
                    );

                    cursor_y += ROW_HEIGHT + ROW_GAP;
                }
            });

            if max_scroll > 0.0 {
                let show_bar = animation::millis().saturating_sub(self.last_scroll_time) < 550;
                let bar_alpha = self.scrollbar_anim.set(show_bar).update().get();

                if bar_alpha > 0.01 {
                    let ratio = list_h / (list_h + max_scroll);
                    let bar_h = (list_h * ratio).max(12.0);
                    let scroll_pct = self.scroll_y / max_scroll;

                    let bar_y = list_y + 2.0 + scroll_pct * (list_h - bar_h - 4.0).max(0.0);

                    canvas.fill(
                        Fill::rect(body_x + body_w - 3.5, bar_y, 2.0, bar_h)
                            .radius(1.0)
                            .color(rgba(130, 138, 158, style::scale_alpha(160.0, bar_alpha))),
                    );
                }
            }
        });
    }

    fn render_input_row(
        &mut self,
        canvas: &mut Canvas,
        ctx: &GuiContext,
        mouse: [f32; 2],
        row_y: f32,
    ) {
        let [box_x, box_y, box_w, box_h] = self.input_box_rect(row_y);
        let [add_x, add_y, add_w, add_h] = self.add_button_rect(row_y);
        let focus_anim = self
            .input_focus
            .set(self.name_input.focused())
            .update()
            .get();

        let add_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && hovering(mouse[0], mouse[1], add_x, add_y, add_w, add_h);

        self.name_input.update(mouse, box_x, box_y, box_w, box_h);

        let mut box_fill = Fill::rect(box_x, box_y, box_w, box_h)
            .radius(style::CONTROL_RADIUS)
            .color(style::input_bg(1.0));

        if focus_anim > 0.01 {
            box_fill = box_fill.outline(
                ctx.accent.with_alpha(style::scale_alpha(170.0, focus_anim)),
                0.75,
            );
        }

        canvas.fill(box_fill);

        self.draw_input_text(canvas, ctx, box_x + 4.5, box_y, box_w - 9.0, box_h);

        canvas.fill(
            Fill::rect(add_x, add_y, add_w, add_h)
                .radius(style::CONTROL_RADIUS)
                .color(if add_hovered {
                    ctx.accent
                } else {
                    ctx.accent.with_alpha(205)
                }),
        );

        canvas.text(
            Text::icon(icons::PLUS, add_x + add_w * 0.5, add_y + 3.25, 7.5)
                .align(Align::Center)
                .color(style::contrast_on(ctx.accent, 1.0)),
        );

        canvas.fill(
            Fill::rect(
                self.x + 6.0,
                row_y + INPUT_ROW_HEIGHT - 0.5,
                self.width - 12.0,
                0.5,
            )
            .color(style::divider(1.0)),
        );
    }

    fn draw_input_text(
        &mut self,
        canvas: &mut Canvas,
        ctx: &GuiContext,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) {
        let raw = self.name_input.value();

        if raw.is_empty() && !self.name_input.focused() {
            canvas.text(
                Text::new("Config name...", x, y + 4.25, 7.25)
                    .face(FontFace::Medium)
                    .color(style::text_muted(0.85)),
            );

            return;
        }

        let before_caret = self.name_input.prefix(self.name_input.caret());
        let caret_x = canvas.text_width(&before_caret, FontFace::Medium, 7.25);
        let shift = (caret_x - width + 2.0).max(0.0);
        let rendered_x = x - shift;

        canvas.scissor(x, y, width, height, |canvas| {
            if self.name_input.focused()
                && let Some((start, end)) = self.name_input.selection_range()
            {
                let start_x = rendered_x
                    + canvas.text_width(&self.name_input.prefix(start), FontFace::Medium, 7.25);
                let end_x = rendered_x
                    + canvas.text_width(&self.name_input.prefix(end), FontFace::Medium, 7.25);

                canvas.fill(
                    Fill::rect(start_x, y + 2.75, end_x - start_x, 8.5)
                        .color(ctx.accent.with_alpha(95)),
                );
            }

            canvas.text(
                Text::new(&raw, rendered_x, y + 4.25, 7.25)
                    .face(FontFace::Medium)
                    .color(style::text_primary(1.0)),
            );

            if self.name_input.focused() {
                self.update_blink();

                if self.show_caret && self.name_input.selection_range().is_none() {
                    canvas.fill(
                        Fill::rect(rendered_x + caret_x, y + 3.25, 0.75, 7.5)
                            .color(style::text_primary(1.0)),
                    );
                }
            }
        });
    }

    fn update_blink(&mut self) {
        let now = animation::millis();

        if now.saturating_sub(self.last_blink) > 500 {
            self.show_caret = !self.show_caret;
            self.last_blink = now;
        }
    }

    fn input_box_rect(&self, row_y: f32) -> [f32; 4] {
        let pad = 6.0;
        let box_h = ADD_BTN_SIZE;
        let box_y = row_y + (INPUT_ROW_HEIGHT - box_h) * 0.5;
        let box_w = self.width - pad * 2.0 - ADD_BTN_SIZE - 4.0;

        [self.x + pad, box_y, box_w, box_h]
    }

    fn add_button_rect(&self, row_y: f32) -> [f32; 4] {
        let pad = 6.0;
        let btn_y = row_y + (INPUT_ROW_HEIGHT - ADD_BTN_SIZE) * 0.5;

        [
            self.x + self.width - pad - ADD_BTN_SIZE,
            btn_y,
            ADD_BTN_SIZE,
            ADD_BTN_SIZE,
        ]
    }

    fn row_action_rects(&self, row_y: f32) -> [f32; 4] {
        let pad_right = 7.0;
        let action_y = row_y + (ROW_HEIGHT - ACTION_SIZE) * 0.5;
        let del_x = self.x + self.width - pad_right - ACTION_SIZE;
        let save_x = del_x - 2.0 - ACTION_SIZE;

        [save_x, action_y, del_x, action_y]
    }

    fn raw_content_height(&self, search: &str) -> f32 {
        let count = self.filtered_profiles(search).len();
        let list_h = if count == 0 {
            EMPTY_HEIGHT
        } else {
            count as f32 * (ROW_HEIGHT + ROW_GAP) + 5.0
        };

        INPUT_ROW_HEIGHT + list_h
    }

    fn calculate_content_height(&self, viewport_height: f32, search: &str) -> f32 {
        let desired = style::HEADER_HEIGHT + self.raw_content_height(search);
        let screen_max = viewport_height - self.y - 40.0;

        desired
            .min(340.0_f32.min(screen_max))
            .max(style::HEADER_HEIGHT)
            - style::HEADER_HEIGHT
    }
}
