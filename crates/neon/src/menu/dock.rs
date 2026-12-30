use neon_ui::{Color, Key};

use crate::{
    config,
    menu::{
        CaptureTarget,
        account::AccountSwitcher,
        color_picker::{ColorEditor, StandalonePlacement},
        context::{GuiContext, PopupId, hovering},
        hud_editor::HudEditor,
        key, start_capture, style,
    },
    ui::{
        animation::{self, Animator, Ease},
        canvas::{Align, Canvas, Fill, Text},
        color::{Rgba, rgba},
        font::FontFace,
        icons,
        input::{Button, KeyEvent, MouseEvent},
        text_box::TextBox,
        theme::{self, ACCENTS},
    },
};

const COLOR_COUNT: usize = 11;

pub struct BottomDock {
    search: TextBox,
    search_focus: Animator,
    last_blink: u64,
    show_caret: bool,
    click_anims: [Animator; COLOR_COUNT],
    custom_picker: ColorEditor,
    clicking_color: Option<usize>,
    clicking_unload: bool,
    clicking_hud: bool,
    clicking_account: bool,
    editing_hud: bool,
    hud_editor: HudEditor,
    switcher: AccountSwitcher,
    dock_rect: [f32; 4],
    search_rect: [f32; 4],
    search_clear_rect: [f32; 4],
    dot_rects: [[f32; 4]; COLOR_COUNT],
    custom_rect: [f32; 4],
    keybind_rect: [f32; 4],
    hud_rect: [f32; 4],
    account_rect: [f32; 4],
    unload_rect: [f32; 4],
}

impl BottomDock {
    pub fn new() -> Self {
        Self {
            search: TextBox::default(),
            search_focus: Animator::new(150.0, Ease::QuadOut),
            last_blink: 0,
            show_caret: false,
            click_anims: std::array::from_fn(|_| Animator::new(160.0, Ease::BackOut)),
            custom_picker: ColorEditor::new(theme::selected_accent()),
            clicking_color: None,
            clicking_unload: false,
            clicking_hud: false,
            clicking_account: false,
            editing_hud: false,
            hud_editor: HudEditor::new(),
            switcher: AccountSwitcher::new(),
            dock_rect: [0.0; 4],
            search_rect: [0.0; 4],
            search_clear_rect: [0.0; 4],
            dot_rects: [[0.0; 4]; COLOR_COUNT],
            custom_rect: [0.0; 4],
            keybind_rect: [0.0; 4],
            hud_rect: [0.0; 4],
            account_rect: [0.0; 4],
            unload_rect: [0.0; 4],
        }
    }

    pub fn reset_search(&mut self) {
        self.search.set_value("");
        self.search.set_caret(0);
        self.search.set_focused(false);
        self.search_focus.value(0.0);
    }

    pub fn search_value(&self) -> String {
        self.search.value()
    }

    pub fn focus_search(&mut self) {
        self.search.set_focused(true);
    }

    pub fn is_focused(&self) -> bool {
        self.search.focused() || self.custom_picker.is_focused() || self.switcher.is_focused()
    }

    pub fn is_switcher_open(&self) -> bool {
        self.switcher.is_open()
    }

    pub fn close_switcher(&mut self) {
        self.switcher.close();
    }

    pub fn render_switcher(
        &mut self,
        canvas: &mut Canvas,
        accent: Color,
        mouse: [f32; 2],
        viewport: [f32; 2],
    ) {
        self.switcher.render(canvas, accent, mouse, viewport);
    }

    pub fn on_switcher_mouse(&mut self, event: &MouseEvent) {
        self.switcher.on_mouse(event);
    }

    pub fn on_switcher_key(&mut self, event: &KeyEvent) {
        self.switcher.on_key(event);
    }

    pub fn close_popup(&mut self) {
        self.custom_picker.close();
    }

    pub fn is_editing_hud(&self) -> bool {
        self.editing_hud
    }

    pub fn stop_hud_editing(&mut self) {
        self.editing_hud = false;
        crate::hud::set_editing(false);
        self.hud_editor.stop();
    }

    pub fn render_hud_editor(
        &mut self,
        canvas: &mut Canvas,
        accent: Color,
        mouse: [f32; 2],
        viewport: [f32; 2],
    ) {
        self.hud_editor.render(canvas, accent, mouse, viewport);
    }

    pub fn on_hud_mouse(&mut self, event: &MouseEvent) {
        self.hud_editor.on_mouse(event);
    }

    pub fn render(
        &mut self,
        canvas: &mut Canvas,
        ctx: &mut GuiContext,
        mouse: [f32; 2],
        viewport: [f32; 2],
    ) {
        const DOT_SIZE: f32 = 6.5;
        const DOT_GAP: f32 = 3.5;
        const DIV_GAP: f32 = 5.0;

        let key_label = key().label();
        let key_text_w = canvas.text_width(key_label, FontFace::Medium, 6.5);
        let key_w = (key_text_w + 20.5).max(34.0);
        let dots_w = COLOR_COUNT as f32 * (DOT_SIZE + DOT_GAP) - DOT_GAP;
        let div_total = DIV_GAP + 0.5 + DIV_GAP;

        const SEARCH_W: f32 = 114.0;
        const GAP: f32 = 4.0;
        const CUSTOM_W: f32 = 16.0;
        const HUD_W: f32 = 16.0;
        const ACCOUNT_W: f32 = 16.0;
        const UNLOAD_W: f32 = 16.0;
        const CONTROL_H: f32 = 16.0;
        const PAD: f32 = 4.0;
        const DOCK_HEIGHT: f32 = CONTROL_H + PAD * 2.0;

        let total_w = PAD
            + SEARCH_W
            + div_total
            + dots_w
            + GAP
            + CUSTOM_W
            + div_total
            + key_w
            + GAP
            + HUD_W
            + GAP
            + ACCOUNT_W
            + div_total
            + UNLOAD_W
            + PAD;
        let x = (viewport[0] - total_w) * 0.5;
        let y = viewport[1] - DOCK_HEIGHT - 8.0;
        let row_y = y + PAD;

        self.dock_rect = [x, y, total_w, DOCK_HEIGHT];

        canvas.fill(
            Fill::rect(x, y, total_w, DOCK_HEIGHT)
                .radius(style::PANEL_RADIUS)
                .color(style::shell_bg(1.0))
                .blur(theme::blur_enabled())
                .shadow(theme::shadow_radius().max(10.0), rgba(0, 0, 0, 185)),
        );

        let mut cx = x + PAD;

        self.search_rect = [cx, row_y, SEARCH_W, CONTROL_H];
        self.search_clear_rect = [0.0; 4];

        let focus = self.search_focus.set(self.search.focused()).update().get();
        let search_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && hovering(mouse[0], mouse[1], cx, row_y, SEARCH_W, CONTROL_H);

        self.search.update(mouse, cx, row_y, SEARCH_W, CONTROL_H);

        let mut search_fill = Fill::rect(cx, row_y, SEARCH_W, CONTROL_H)
            .radius(style::CONTROL_RADIUS)
            .color(if search_hovered || self.search.focused() {
                style::surface_hover(1.0)
            } else {
                style::surface_elevated(1.0)
            });

        if focus > 0.01 {
            search_fill = search_fill.outline(
                ctx.accent.with_alpha(style::scale_alpha(165.0, focus)),
                0.75,
            );
        }

        canvas.fill(search_fill);
        canvas.text(
            Text::icon(icons::SEARCH, cx + 5.0, row_y + 4.5, 6.75)
                .color(style::text_muted(1.0).mix(ctx.accent, focus)),
        );

        let raw = self.search.value();
        let has_clear = !raw.is_empty();
        let text_x = cx + 15.0;
        let text_w = (SEARCH_W - 15.0 - if has_clear { 14.0 } else { 4.0 }).max(10.0);

        if raw.is_empty() && !self.search.focused() {
            canvas.text(
                Text::new("Search...", text_x, row_y + 5.5, 6.75)
                    .face(FontFace::Medium)
                    .color(style::text_muted(0.85)),
            );
        } else {
            let before = self.search.prefix(self.search.caret());
            let caret_x = canvas.text_width(&before, FontFace::Medium, 6.75);
            let shift = (caret_x - text_w + 2.0).max(0.0);
            let rendered_x = text_x - shift;

            canvas.scissor(text_x, row_y, text_w, CONTROL_H, |canvas| {
                if self.search.focused()
                    && let Some((start, end)) = self.search.selection_range()
                {
                    let sx = rendered_x
                        + canvas.text_width(&self.search.prefix(start), FontFace::Medium, 6.75);
                    let ex = rendered_x
                        + canvas.text_width(&self.search.prefix(end), FontFace::Medium, 6.75);

                    canvas.fill(
                        Fill::rect(sx, row_y + 3.75, ex - sx, 8.5).color(ctx.accent.with_alpha(95)),
                    );
                }

                canvas.text(
                    Text::new(&raw, rendered_x, row_y + 5.5, 6.75)
                        .face(FontFace::Medium)
                        .color(style::text_primary(1.0)),
                );

                if self.search.focused() {
                    let now = animation::millis();

                    if now.saturating_sub(self.last_blink) > 500 {
                        self.show_caret = !self.show_caret;
                        self.last_blink = now;
                    }

                    if self.show_caret && self.search.selection_range().is_none() {
                        canvas.fill(
                            Fill::rect(rendered_x + caret_x, row_y + 4.25, 0.75, 7.5)
                                .color(style::text_primary(1.0)),
                        );
                    }
                }
            });
        }

        if has_clear {
            let clear_x = cx + SEARCH_W - 12.5;
            let clear_y = row_y + 1.5;
            let clear_s = 13.0;

            let clear_hovered = hovering(mouse[0], mouse[1], clear_x, clear_y, clear_s, clear_s);

            self.search_clear_rect = [clear_x, clear_y, clear_s, clear_s];

            canvas.text(
                Text::icon(icons::X, clear_x + clear_s * 0.5, clear_y + 3.25, 6.5)
                    .align(Align::Center)
                    .color(if clear_hovered {
                        style::text_primary(1.0)
                    } else {
                        style::text_muted(1.0)
                    }),
            );
        }

        cx += SEARCH_W + DIV_GAP;

        canvas.fill(Fill::rect(cx, y + 6.0, 0.5, DOCK_HEIGHT - 12.0).color(style::divider(1.0)));
        cx += 0.5 + DIV_GAP;

        let selected = theme::selected_accent();
        let colors = palette();
        let dot_y = y + (DOCK_HEIGHT - DOT_SIZE) * 0.5;

        for (index, &color) in colors.iter().enumerate() {
            let dot_x = cx + index as f32 * (DOT_SIZE + DOT_GAP);

            self.dot_rects[index] = [dot_x - 1.5, dot_y - 2.0, DOT_SIZE + 3.0, DOT_SIZE + 4.0];

            let hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
                && hovering(
                    mouse[0],
                    mouse[1],
                    dot_x - 1.5,
                    dot_y - 2.0,
                    DOT_SIZE + 3.0,
                    DOT_SIZE + 4.0,
                );
            let is_selected = selected == color;
            let anim = self.click_anims[index].update().get();

            let mut scale_mul = 1.0 + 0.3 * anim + if hovered { 0.12 } else { 0.0 };

            if self.clicking_color == Some(index) {
                scale_mul *= 0.85;
            }

            let center_x = dot_x + DOT_SIZE * 0.5;
            let center_y = dot_y + DOT_SIZE * 0.5;
            let radius = DOT_SIZE * 0.5 * scale_mul;

            if is_selected {
                canvas.fill(
                    Fill::circle(center_x, center_y, radius + 1.5)
                        .color(Color::TRANSPARENT)
                        .outline(color.with_alpha(200), 0.75),
                );
            }

            canvas.fill(Fill::circle(center_x, center_y, radius).color(color));
        }

        cx += dots_w + GAP;

        self.custom_rect = [cx, row_y, CUSTOM_W, CONTROL_H];

        let custom_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && hovering(mouse[0], mouse[1], cx, row_y, CUSTOM_W, CONTROL_H);
        let picker_open = self.custom_picker.render_standalone_popup(
            canvas,
            ctx,
            PopupId::DockAccent,
            StandalonePlacement {
                mouse,
                button: [cx, row_y, CUSTOM_W, CONTROL_H],
                popup_x: cx + CUSTOM_W * 0.5 - 68.0,
                popup_bottom: y - 6.0,
            },
            selected,
            &mut |color| {
                theme::select_accent(color);
                config::save();
            },
        );

        canvas.fill(
            Fill::rect(cx, row_y, CUSTOM_W, CONTROL_H)
                .radius(style::CONTROL_RADIUS)
                .color(if picker_open {
                    selected.with_alpha(38)
                } else if custom_hovered {
                    style::surface_hover(1.0)
                } else {
                    style::surface_elevated(1.0)
                }),
        );
        canvas.text(
            Text::icon(icons::PIPETTE, cx + CUSTOM_W * 0.5, row_y + 4.5, 6.75)
                .align(Align::Center)
                .color(selected),
        );

        cx += CUSTOM_W + DIV_GAP;

        canvas.fill(Fill::rect(cx, y + 6.0, 0.5, DOCK_HEIGHT - 12.0).color(style::divider(1.0)));
        cx += 0.5 + DIV_GAP;

        self.keybind_rect = [cx, row_y, key_w, CONTROL_H];

        let key_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && hovering(mouse[0], mouse[1], cx, row_y, key_w, CONTROL_H);

        canvas.fill(
            Fill::rect(cx, row_y, key_w, CONTROL_H)
                .radius(style::CONTROL_RADIUS)
                .color(if key_hovered {
                    style::surface_hover(1.0)
                } else {
                    style::surface_elevated(1.0)
                }),
        );
        canvas.text(Text::icon(icons::KEYBOARD, cx + 5.0, row_y + 4.75, 6.5).color(ctx.accent));
        canvas.text(
            Text::new(key_label, cx + 15.0, row_y + 5.5, 6.5)
                .face(FontFace::Medium)
                .color(style::text_primary(1.0)),
        );

        cx += key_w + GAP;

        self.hud_rect = [cx, row_y, HUD_W, CONTROL_H];

        let hud_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && hovering(mouse[0], mouse[1], cx, row_y, HUD_W, CONTROL_H);

        canvas.fill(
            Fill::rect(cx, row_y, HUD_W, CONTROL_H)
                .radius(style::CONTROL_RADIUS)
                .color(if self.editing_hud {
                    ctx.accent.with_alpha(38)
                } else if hud_hovered {
                    style::surface_hover(1.0)
                } else {
                    style::surface_elevated(1.0)
                }),
        );
        canvas.text(
            Text::icon(icons::LAYOUT_TEMPLATE, cx + HUD_W * 0.5, row_y + 4.5, 6.75)
                .align(Align::Center)
                .color(if self.editing_hud {
                    ctx.accent
                } else {
                    style::text_secondary(1.0)
                }),
        );

        cx += HUD_W + GAP;

        self.account_rect = [cx, row_y, ACCOUNT_W, CONTROL_H];

        let account_open = self.switcher.is_open();
        let account_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && hovering(mouse[0], mouse[1], cx, row_y, ACCOUNT_W, CONTROL_H);

        canvas.fill(
            Fill::rect(cx, row_y, ACCOUNT_W, CONTROL_H)
                .radius(style::CONTROL_RADIUS)
                .color(if account_open {
                    ctx.accent.with_alpha(38)
                } else if account_hovered {
                    style::surface_hover(1.0)
                } else {
                    style::surface_elevated(1.0)
                }),
        );
        canvas.text(
            Text::icon(icons::USERS, cx + ACCOUNT_W * 0.5, row_y + 4.5, 6.75)
                .align(Align::Center)
                .color(if account_open {
                    ctx.accent
                } else {
                    style::text_secondary(1.0)
                }),
        );

        cx += ACCOUNT_W + DIV_GAP;

        canvas.fill(Fill::rect(cx, y + 6.0, 0.5, DOCK_HEIGHT - 12.0).color(style::divider(1.0)));
        cx += 0.5 + DIV_GAP;

        self.unload_rect = [cx, row_y, UNLOAD_W, CONTROL_H];

        let unload_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && hovering(mouse[0], mouse[1], cx, row_y, UNLOAD_W, CONTROL_H);

        canvas.fill(
            Fill::rect(cx, row_y, UNLOAD_W, CONTROL_H)
                .radius(style::CONTROL_RADIUS)
                .color(if unload_hovered {
                    style::danger(0.42)
                } else {
                    style::danger(0.24)
                }),
        );
        canvas.text(
            Text::icon(icons::POWER, cx + UNLOAD_W * 0.5, row_y + 4.5, 7.0)
                .align(Align::Center)
                .color(style::danger(1.0)),
        );
    }

    pub fn on_mouse(&mut self, event: &MouseEvent, ctx: &mut GuiContext) -> bool {
        let [dx, dy, dw, dh] = self.dock_rect;

        if event.clicked(Button::Left) {
            if !hovering(event.x, event.y, dx, dy, dw, dh) {
                self.search.set_focused(false);

                return false;
            }

            let [cx, cy, cw, ch] = self.search_clear_rect;

            if cw > 0.0 && hovering(event.x, event.y, cx, cy, cw, ch) {
                self.reset_search();

                return true;
            }

            let [sx, sy, sw, sh] = self.search_rect;

            if sw > 0.0 && hovering(event.x, event.y, sx, sy, sw, sh) {
                self.search.update([event.x, event.y], sx, sy, sw, sh);
                self.search.clicked(Button::Left);

                return true;
            }

            self.search.set_focused(false);

            for (index, &[bx, by, bw, bh]) in self.dot_rects.iter().enumerate() {
                if bw > 0.0 && hovering(event.x, event.y, bx, by, bw, bh) {
                    self.clicking_color = Some(index);

                    return true;
                }
            }

            let [px, py, pw, ph] = self.custom_rect;

            if pw > 0.0 && hovering(event.x, event.y, px, py, pw, ph) {
                self.custom_picker.on_button_mouse(
                    event,
                    ctx,
                    PopupId::DockAccent,
                    theme::selected_accent(),
                );

                return true;
            }

            let [kx, ky, kw, kh] = self.keybind_rect;

            if kw > 0.0 && hovering(event.x, event.y, kx, ky, kw, kh) {
                start_capture(CaptureTarget::MenuKey);

                return true;
            }

            let [hx, hy, hw, hh] = self.hud_rect;

            if hw > 0.0 && hovering(event.x, event.y, hx, hy, hw, hh) {
                self.clicking_hud = true;

                return true;
            }

            let [ax, ay, aw, ah] = self.account_rect;

            if aw > 0.0 && hovering(event.x, event.y, ax, ay, aw, ah) {
                self.clicking_account = true;

                return true;
            }

            let [ux, uy, uw, uh] = self.unload_rect;

            if uw > 0.0 && hovering(event.x, event.y, ux, uy, uw, uh) {
                self.clicking_unload = true;

                return true;
            }

            return true;
        }

        if event.released(Button::Left) {
            if self.clicking_hud {
                self.clicking_hud = false;

                let [hx, hy, hw, hh] = self.hud_rect;

                if hovering(event.x, event.y, hx, hy, hw, hh) {
                    if self.editing_hud {
                        self.stop_hud_editing();
                    } else {
                        self.editing_hud = true;
                        crate::hud::set_editing(true);
                    }
                }

                return true;
            }

            if self.clicking_account {
                self.clicking_account = false;

                let [ax, ay, aw, ah] = self.account_rect;

                if hovering(event.x, event.y, ax, ay, aw, ah) {
                    self.switcher.toggle();
                }

                return true;
            }

            if self.clicking_unload {
                self.clicking_unload = false;

                let [ux, uy, uw, uh] = self.unload_rect;

                if hovering(event.x, event.y, ux, uy, uw, uh) {
                    crate::unload::request();
                }

                return true;
            }

            if let Some(index) = self.clicking_color.take() {
                let [bx, by, bw, bh] = self.dot_rects[index];

                if hovering(event.x, event.y, bx, by, bw, bh) {
                    self.click_anims[index].value(1.0);
                    self.click_anims[index].target(0.0);
                    theme::select_accent(palette()[index]);
                    config::save();
                }

                return true;
            }
        }

        false
    }

    pub fn on_key(&mut self, event: &KeyEvent) -> bool {
        if !self.search.focused() {
            return false;
        }

        match event {
            KeyEvent::Key {
                key: Key::Escape, ..
            } => {
                if !self.search.is_empty() {
                    self.reset_search();
                    self.search.set_focused(true);
                } else {
                    self.search.set_focused(false);
                }

                true
            }

            KeyEvent::Key { key, modifiers } => {
                self.search.key_pressed(*key, *modifiers);

                true
            }

            KeyEvent::Char(ch) => {
                self.search.char_typed(*ch);

                true
            }

            KeyEvent::Paste(text) => {
                self.search.paste(text);

                true
            }
        }
    }

    pub fn on_popup_mouse(&mut self, event: &MouseEvent, ctx: &mut GuiContext) -> bool {
        self.custom_picker
            .on_popup_mouse(event, ctx, theme::selected_accent(), &mut |color| {
                theme::select_accent(color);
                config::save();
            })
    }

    pub fn on_popup_key(&mut self, event: &KeyEvent) -> bool {
        self.custom_picker.on_popup_key(event, &mut |color| {
            theme::select_accent(color);
            config::save();
        })
    }
}

fn palette() -> [Color; COLOR_COUNT] {
    let accents = &*ACCENTS;

    [
        accents.emerald,
        accents.mint,
        accents.violet,
        accents.indigo,
        accents.rose,
        accents.coral,
        accents.amber,
        accents.saffron,
        accents.blue,
        accents.cyan,
        accents.white,
    ]
}
