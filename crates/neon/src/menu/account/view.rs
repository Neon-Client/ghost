use neon_ui::Color;

use super::{
    AccountSwitcher, Action, CopyTarget, Form, Hit, OUTSIDE, Page, Rect,
    motion::Slot,
    widgets::{
        BUTTON_H, ButtonStyle, FIELD_H, FieldStyle, Look, avatar, button, centered_label,
        fitted_label, icon, icon_button, icon_tile, label, paragraph, spinner, text_field, warning,
    },
};
use crate::{
    account::{self, AccountView, AuthPhase, LoginKind, Snapshot},
    menu::{context::POPUP_LAYER, style},
    ui::{
        animation,
        canvas::{Canvas, Fill},
        color::{Rgba, rgba},
        font::FontFace,
        icons, theme,
    },
};

const WINDOW: [f32; 2] = [380.0, 240.0];
const SCREEN_MARGIN: f32 = 4.0;
const DOCK_SPACE: f32 = 36.0;
const HEADER_H: f32 = 28.0;
const SIDEBAR_W: f32 = 150.0;
const PAD: f32 = 10.0;
const ENTRANCE_SHIFT: f32 = 6.0;
const ROW_H: f32 = 32.0;
const ROW_GAP: f32 = 2.0;
const TABS_H: f32 = 24.0;
const GAP: f32 = 6.0;
const TABS: [(LoginKind, &str); 3] = [
    (LoginKind::Microsoft, icons::USER),
    (LoginKind::Cookie, icons::COOKIE),
    (LoginKind::Offline, icons::WIFI_OFF),
];

pub fn centered_window(viewport: [f32; 2]) -> Rect {
    let [width, height] = [0, 1].map(|axis| WINDOW[axis].min(viewport[axis] - SCREEN_MARGIN * 2.0));
    let x = ((viewport[0] - width) * 0.5).round();
    let y = ((viewport[1] - DOCK_SPACE - height) * 0.5)
        .round()
        .max(SCREEN_MARGIN);

    [x, y, width, height]
}

impl AccountSwitcher {
    pub(super) fn draw(
        &mut self,
        canvas: &mut Canvas,
        accent: Color,
        mouse: [f32; 2],
        viewport: [f32; 2],
        visibility: f32,
    ) {
        let snapshot = account::snapshot();
        let window = self.window;
        let [x, y, width, height] = window;
        let look = Look {
            accent,
            mouse: if self.open { mouse } else { OUTSIDE },
            pressed: self.pressed,
        };

        self.hits.clear();

        canvas.on_layer(POPUP_LAYER, |canvas| {
            canvas.reset_zoom();
            canvas.faded(visibility, |canvas| {
                canvas
                    .fill(Fill::rect(0.0, 0.0, viewport[0], viewport[1]).color(rgba(0, 0, 0, 110)));
                canvas.scaled_around(
                    x + width * 0.5,
                    y + height * 0.5,
                    0.94 + 0.06 * visibility,
                    |canvas| {
                        self.draw_shell(canvas, look, window);
                        self.draw_sidebar(canvas, look, &snapshot, window);
                        self.draw_content(canvas, look, &snapshot, window);
                    },
                );
            });
        });
    }

    fn hit(&mut self, rect: Rect, act: Action) {
        self.hits.push(Hit { rect, action: act });
    }

    fn draw_shell(&mut self, canvas: &mut Canvas, look: Look, window: Rect) {
        let [x, y, width, height] = window;
        let radius = style::PANEL_RADIUS;

        canvas.fill(
            Fill::rect(x, y, width, height)
                .radius(radius)
                .color(style::shell_bg(1.0))
                .blur(theme::blur_enabled())
                .shadow(theme::shadow_radius().max(14.0), rgba(0, 0, 0, 200)),
        );
        canvas.fill(
            Fill::rect(x, y, width, HEADER_H)
                .radii(radius, radius, 0.0, 0.0)
                .color(style::header_bg(1.0)),
        );
        canvas.fill(
            Fill::rect(x, y + HEADER_H + 0.5, SIDEBAR_W, height - HEADER_H - 0.5)
                .radii(0.0, 0.0, 0.0, radius)
                .color(style::drawer_bg(0.6)),
        );
        canvas.fill(Fill::rect(x, y + HEADER_H, width, 0.5).color(style::divider(1.0)));
        canvas.fill(
            Fill::rect(x + SIDEBAR_W, y + HEADER_H, 0.5, height - HEADER_H)
                .color(style::divider(1.0)),
        );

        let center_y = y + HEADER_H * 0.5;

        canvas.fill(
            Fill::rect(x + 7.0, center_y - 8.0, 16.0, 16.0)
                .radius(style::CONTROL_RADIUS)
                .color(look.accent.with_alpha(42)),
        );
        icon(canvas, icons::USERS, 9.0, [x + 15.0, center_y], look.accent);
        label(
            canvas,
            "Accounts",
            FontFace::Semibold,
            9.25,
            x + 29.0,
            center_y,
            style::text_primary(1.0),
        );

        let close = [x + width - 23.0, center_y - 8.0, 16.0, 16.0];

        icon_button(
            canvas,
            &mut self.motion,
            look,
            close,
            icons::X,
            style::danger(1.0),
        );
        self.hit(close, Action::Close);
    }

    fn draw_sidebar(
        &mut self,
        canvas: &mut Canvas,
        look: Look,
        snapshot: &Snapshot,
        [x, y, _, height]: Rect,
    ) {
        let inner_x = x + PAD;
        let inner_w = SIDEBAR_W - PAD * 2.0;
        let add_y = y + height - PAD - BUTTON_H;
        let list_y = y + HEADER_H + PAD;

        let list_h = (add_y - PAD - list_y).max(0.0);

        self.list = [x, list_y, SIDEBAR_W, list_h];

        if snapshot.accounts.is_empty() {
            let center = [x + SIDEBAR_W * 0.5, list_y + list_h * 0.5];

            icon(
                canvas,
                icons::USERS,
                16.0,
                [center[0], center[1] - 10.0],
                style::text_muted(0.6),
            );
            centered_label(
                canvas,
                "No accounts yet",
                FontFace::Medium,
                7.5,
                [center[0], center[1] + 7.0],
                style::text_muted(1.0),
            );
        }

        let content_h = snapshot.accounts.len() as f32 * (ROW_H + ROW_GAP) - ROW_GAP;
        let max_scroll = (content_h - list_h).max(0.0);

        self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_scroll);
        self.scroll_y +=
            (self.target_scroll_y - self.scroll_y) * (0.03 * animation::delta()).clamp(0.0, 1.0);

        let viewed_id = self
            .selected
            .filter(|id| snapshot.accounts.iter().any(|account| account.id == *id))
            .or(snapshot.active);

        canvas.scissor(x, list_y, SIDEBAR_W, list_h, |canvas| {
            for (index, account) in snapshot.accounts.iter().enumerate() {
                let top = index as f32 * (ROW_H + ROW_GAP);
                let row_y =
                    list_y - self.scroll_y + self.motion.value(Slot::RowTop(account.id), top);
                let entrance = self
                    .motion
                    .value_from(Slot::RowEntrance(account.id), 0.0, 1.0);
                let row = [inner_x, row_y, inner_w, ROW_H];

                if row_y + ROW_H > list_y && row_y < list_y + list_h {
                    let active = snapshot.active == Some(account.id);
                    let selected = !self.adding && viewed_id == Some(account.id);

                    canvas.faded(entrance, |canvas| {
                        self.draw_row(canvas, look, account, active, selected, row);
                    });
                }
            }
        });
        self.draw_scrollbar(canvas, max_scroll);

        let add = [inner_x, add_y, inner_w, BUTTON_H];
        let add_look = if self.adding {
            ButtonStyle::Selected
        } else {
            ButtonStyle::Secondary
        };

        button(
            canvas,
            &mut self.motion,
            look,
            add,
            add_look,
            Some(icons::PLUS),
            "Add account",
        );
        self.hit(add, Action::ShowAdd);
    }

    fn draw_row(
        &mut self,
        canvas: &mut Canvas,
        look: Look,
        account: &AccountView,
        active: bool,
        selected: bool,
        row: Rect,
    ) {
        const AVATAR: f32 = 22.0;
        const ACTION: f32 = 16.0;

        let [x, y, width, height] = row;
        let visible = clip(row, self.list);
        let hovered = look.hovers(visible);

        let center_y = y + height * 0.5;

        let fill = match (active, selected, hovered) {
            (true, _, true) => look.accent.with_alpha(44),
            (true, _, false) => look.accent.with_alpha(32),
            (false, true, true) => style::surface_hover(1.0),
            (false, true, false) => style::surface_elevated(1.0),
            (false, false, true) => style::surface_elevated(1.0),
            (false, false, false) => style::surface_elevated(0.0),
        };
        let fill = self.motion.color(Slot::RowFill(account.id), fill);
        let removable = hovered && !account.switching;
        let remove_shown = self.motion.value(
            Slot::RowRemove(account.id),
            if removable { 1.0 } else { 0.0 },
        );

        canvas.fill(
            Fill::rect(x, y, width, height)
                .radius(style::CARD_RADIUS)
                .color(fill),
        );

        avatar(
            canvas,
            look,
            account,
            [x + 5.0, center_y - AVATAR * 0.5],
            AVATAR,
            active,
        );
        self.hit(
            visible,
            Action::ClickAccount(account.id, account.kind, account.needs_reauth),
        );

        let text_x = x + AVATAR + 12.0;
        let action = [
            x + width - ACTION - 5.0,
            center_y - ACTION * 0.5,
            ACTION,
            ACTION,
        ];

        let text_w = action[0] - text_x - 3.0;
        let (detail, detail_color) = if account.switching {
            ("Switching...", look.accent)
        } else if account.needs_reauth {
            ("Sign in again", warning())
        } else {
            (account.kind.label(), style::text_muted(1.0))
        };

        fitted_label(
            canvas,
            &account.name,
            FontFace::Semibold,
            8.25,
            [text_x, center_y - 5.0],
            text_w,
            style::text_primary(1.0),
        );
        fitted_label(
            canvas,
            detail,
            FontFace::Medium,
            7.0,
            [text_x, center_y + 5.5],
            text_w,
            detail_color,
        );

        let action_center = [action[0] + ACTION * 0.5, center_y];

        if account.switching {
            spinner(canvas, 9.0, action_center, look.accent);
        } else if active {
            canvas.faded(1.0 - remove_shown, |canvas| {
                icon(canvas, icons::CHECK, 9.0, action_center, look.accent);
            });
        }

        if remove_shown > 0.0 {
            let tint = if look.hovers(action) {
                style::danger(1.0)
            } else {
                style::text_muted(1.0)
            };

            canvas.faded(remove_shown, |canvas| {
                icon(canvas, icons::TRASH_2, 8.5, action_center, tint);
            });
        }

        if removable {
            self.hit(clip(action, self.list), Action::AskRemove(account.id));
        }
    }

    fn draw_scrollbar(&mut self, canvas: &mut Canvas, max_scroll: f32) {
        if max_scroll <= 0.0 {
            return;
        }

        let [x, y, width, height] = self.list;
        let scrolling = animation::millis().saturating_sub(self.last_scroll_time) < 550;
        let alpha = self.scrollbar_anim.set(scrolling).update().get();
        let bar_h = (height * height / (height + max_scroll)).max(12.0);

        let bar_y = y + self.scroll_y / max_scroll * (height - bar_h);

        canvas.fill(
            Fill::rect(x + width - 3.5, bar_y, 2.0, bar_h)
                .radius(1.0)
                .color(rgba(130, 138, 158, style::scale_alpha(160.0, alpha))),
        );
    }

    fn draw_content(
        &mut self,
        canvas: &mut Canvas,
        look: Look,
        snapshot: &Snapshot,
        [x, y, width, height]: Rect,
    ) {
        let area = [
            x + SIDEBAR_W + PAD,
            y + HEADER_H + PAD,
            width - SIDEBAR_W - PAD * 2.0,
            height - HEADER_H - PAD * 2.0,
        ];
        let find = |id: Option<u64>| {
            snapshot
                .accounts
                .iter()
                .find(|account| Some(account.id) == id)
        };

        let removing = find(self.remove_target);
        let viewed = find(self.selected).or_else(|| find(snapshot.active));

        let page = match (removing, viewed) {
            (Some(target), _) => Page::Remove(target.id),
            _ if self.adding || snapshot.accounts.is_empty() => Page::Add,
            (None, Some(account)) => Page::Active(account.id),
            (None, None) => Page::NothingSelected,
        };
        let progress = self.page.follow(page);
        let area = entering(area, progress);

        canvas.faded(progress, |canvas| match (page, removing, viewed) {
            (Page::Remove(_), Some(target), _) => self.draw_remove(canvas, look, target, area),
            (Page::Add, ..) => self.draw_add(canvas, look, area),

            (Page::Active(_), _, Some(account)) => {
                let is_active = snapshot.active == Some(account.id);

                self.draw_account(canvas, look, account, is_active, area);
            }

            _ => draw_nothing_selected(canvas, area),
        });
    }

    fn draw_account(
        &mut self,
        canvas: &mut Canvas,
        look: Look,
        account: &AccountView,
        is_active: bool,
        area: Rect,
    ) {
        const AVATAR: f32 = 40.0;
        const FACT_H: f32 = 22.0;

        let [x, y, width, _] = area;
        let text_x = x + AVATAR + 10.0;
        let online = account.kind != LoginKind::Offline;
        let (status, status_color) = if account.switching {
            ("Switching...", look.accent)
        } else if account.needs_reauth {
            ("Sign in again to play online", warning())
        } else if is_active {
            ("In use", look.accent)
        } else {
            ("Double-click to switch", style::text_muted(1.0))
        };

        avatar(canvas, look, account, [x, y], AVATAR, is_active);
        fitted_label(
            canvas,
            &account.name,
            FontFace::Semibold,
            11.5,
            [text_x, y + 13.0],
            width - AVATAR - 10.0,
            style::text_primary(1.0),
        );
        canvas.fill(Fill::circle(text_x + 2.5, y + 28.0, 2.0).color(status_color));
        label(
            canvas,
            status,
            FontFace::Medium,
            7.5,
            text_x + 8.0,
            y + 28.0,
            status_color,
        );

        let facts = [
            ("Login type", account.kind.label()),
            (
                "Servers",
                if online {
                    "Online and offline"
                } else {
                    "Offline mode only"
                },
            ),
        ];
        let facts_y = y + AVATAR + 14.0;

        canvas.fill(
            Fill::rect(x, facts_y, width, FACT_H * facts.len() as f32)
                .radius(style::CARD_RADIUS)
                .color(style::input_bg(1.0)),
        );

        for (index, (name, value)) in facts.into_iter().enumerate() {
            let row_y = facts_y + FACT_H * index as f32;
            let center_y = row_y + FACT_H * 0.5;
            let value_w = canvas.text_width(value, FontFace::Medium, 7.5);

            if index > 0 {
                canvas
                    .fill(Fill::rect(x + 8.0, row_y, width - 16.0, 0.5).color(style::divider(1.0)));
            }

            label(
                canvas,
                name,
                FontFace::Medium,
                7.5,
                x + 8.0,
                center_y,
                style::text_muted(1.0),
            );
            label(
                canvas,
                value,
                FontFace::Medium,
                7.5,
                x + width - 8.0 - value_w,
                center_y,
                style::text_primary(1.0),
            );
        }

        if !is_active && !account.needs_reauth {
            let [login, remove] = bottom_pair(area);
            let login_look = if account.switching {
                ButtonStyle::Disabled
            } else {
                ButtonStyle::Primary
            };

            button(
                canvas,
                &mut self.motion,
                look,
                login,
                login_look,
                Some(icons::LOG_IN),
                "Log in",
            );
            button(
                canvas,
                &mut self.motion,
                look,
                remove,
                ButtonStyle::Danger,
                Some(icons::TRASH_2),
                "Remove",
            );

            if !account.switching {
                self.hit(login, Action::Login(account.id));
            }

            self.hit(remove, Action::AskRemove(account.id));

            return;
        }

        if !online {
            let remove = bottom_button(area);

            button(
                canvas,
                &mut self.motion,
                look,
                remove,
                ButtonStyle::Danger,
                Some(icons::TRASH_2),
                "Remove",
            );
            self.hit(remove, Action::AskRemove(account.id));

            return;
        }

        let [again, remove] = bottom_pair(area);
        let again_look = if account.needs_reauth {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Secondary
        };

        button(
            canvas,
            &mut self.motion,
            look,
            again,
            again_look,
            Some(icons::REFRESH_CW),
            "Sign in again",
        );
        button(
            canvas,
            &mut self.motion,
            look,
            remove,
            ButtonStyle::Danger,
            Some(icons::TRASH_2),
            "Remove",
        );
        self.hit(again, Action::SignInAgain(account.kind));
        self.hit(remove, Action::AskRemove(account.id));
    }

    fn draw_remove(&mut self, canvas: &mut Canvas, look: Look, account: &AccountView, area: Rect) {
        let [x, y, width, _] = area;

        icon_tile(canvas, icons::TRASH_2, [x, y], 28.0, style::danger(1.0));
        fitted_label(
            canvas,
            &format!("Remove {}?", account.name),
            FontFace::Semibold,
            10.0,
            [x, y + 42.0],
            width,
            style::text_primary(1.0),
        );
        paragraph(
            canvas,
            "Its saved sign-in is deleted from this computer. You can add the account again later.",
            [x, y + 53.0],
            width,
            4,
        );

        let [keep, remove] = bottom_pair(area);

        button(
            canvas,
            &mut self.motion,
            look,
            keep,
            ButtonStyle::Secondary,
            None,
            "Keep",
        );
        button(
            canvas,
            &mut self.motion,
            look,
            remove,
            ButtonStyle::Danger,
            None,
            "Remove",
        );
        self.hit(keep, Action::KeepAccount);
        self.hit(remove, Action::ConfirmRemove(account.id));
    }

    fn draw_add(&mut self, canvas: &mut Canvas, look: Look, area: Rect) {
        let [x, y, width, height] = area;
        let phase = account::auth_phase();
        let busy = matches!(phase, AuthPhase::Starting | AuthPhase::AwaitingCode { .. });
        let failed_here = account::auth_kind() == Some(self.tab);

        self.draw_tabs(canvas, look, busy, [x, y, width, TABS_H]);

        let body = [x, y + TABS_H + 12.0, width, height - TABS_H - 12.0];

        let form = match phase {
            AuthPhase::Error(_) if failed_here => Form::Failed,
            AuthPhase::Idle | AuthPhase::Error(_) => Form::Entry(self.tab),
            AuthPhase::Starting => Form::Busy,
            AuthPhase::AwaitingCode { .. } => Form::Code,
        };
        let progress = self.form.follow(form);
        let body = entering(body, progress);

        canvas.faded(progress, |canvas| match (form, phase) {
            (Form::Failed, AuthPhase::Error(message)) => {
                self.draw_error(canvas, look, &message, body);
            }

            (
                Form::Code,
                AuthPhase::AwaitingCode {
                    user_code,
                    verification_uri,
                },
            ) => self.draw_code(canvas, look, user_code, verification_uri, body),
            (Form::Entry(LoginKind::Microsoft), _) => self.draw_microsoft(canvas, look, body),
            (Form::Entry(LoginKind::Cookie), _) => self.draw_cookie(canvas, look, body),
            (Form::Entry(LoginKind::Offline), _) => self.draw_offline(canvas, look, body),
            _ => self.draw_busy(canvas, look, body),
        });
    }

    fn draw_tabs(&mut self, canvas: &mut Canvas, look: Look, busy: bool, bar: Rect) {
        const INSET: f32 = 2.0;
        const ICON: f32 = 8.0;
        const TEXT: f32 = 7.5;

        let [x, y, width, height] = bar;
        let tab_w = (width - INSET * 2.0) / TABS.len() as f32;

        canvas.fill(
            Fill::rect(x, y, width, height)
                .radius(style::CARD_RADIUS + 1.0)
                .color(style::input_bg(1.0)),
        );

        let selected_index = TABS
            .iter()
            .position(|(kind, _)| *kind == self.tab)
            .unwrap_or_default();
        let pill = self.motion.value(Slot::TabPill, selected_index as f32);

        canvas.fill(
            Fill::rect(
                x + INSET + tab_w * pill,
                y + INSET,
                tab_w,
                height - INSET * 2.0,
            )
            .radius(style::CONTROL_RADIUS)
            .color(look.accent.with_alpha(40)),
        );

        for (index, (kind, glyph)) in TABS.into_iter().enumerate() {
            let tab = [
                x + INSET + tab_w * index as f32,
                y + INSET,
                tab_w,
                height - INSET * 2.0,
            ];
            let selected = self.tab == kind;
            let hovered = !busy && look.hovers(tab);

            let color = if selected {
                look.accent
            } else if hovered {
                style::text_primary(1.0)
            } else {
                style::text_muted(if busy { 0.5 } else { 1.0 })
            };

            let color = self.motion.color(Slot::TabTint(index), color);
            let text_w = canvas.text_width(kind.label(), FontFace::Semibold, TEXT);
            let start = tab[0] + (tab_w - ICON - 4.0 - text_w) * 0.5;
            let center_y = y + height * 0.5;

            icon(canvas, glyph, ICON, [start + ICON * 0.5, center_y], color);
            label(
                canvas,
                kind.label(),
                FontFace::Semibold,
                TEXT,
                start + ICON + 4.0,
                center_y,
                color,
            );

            if !busy {
                self.hit(tab, Action::ShowTab(kind));
            }
        }
    }

    fn draw_microsoft(&mut self, canvas: &mut Canvas, look: Look, body: Rect) {
        draw_intro(
            canvas,
            "Sign in with Microsoft",
            "You get a short code to enter on Microsoft's website. Your password is never typed here.",
            body,
        );

        let submit = bottom_button(body);

        button(
            canvas,
            &mut self.motion,
            look,
            submit,
            ButtonStyle::Primary,
            Some(icons::LOG_IN),
            "Get a code",
        );
        self.hit(submit, Action::BeginMicrosoft);
    }

    fn draw_cookie(&mut self, canvas: &mut Canvas, look: Look, body: Rect) {
        let end = draw_intro(
            canvas,
            "Sign in with cookies",
            "Paste your login.live.com cookies, or open or drag in the cookie file. Saved encrypted on this computer.",
            body,
        );
        let field = [body[0], end + 8.0, body[2], FIELD_H];
        let paste = [
            field[0] + field[2] - 20.0,
            field[1] + 3.0,
            16.0,
            FIELD_H - 6.0,
        ];

        text_field(
            canvas,
            &mut self.motion,
            look,
            &self.cookie_input,
            field,
            FieldStyle {
                placeholder: "Cookies",
                masked: true,
                trailing: 18.0,
            },
        );
        icon_button(
            canvas,
            &mut self.motion,
            look,
            paste,
            icons::CLIPBOARD_PASTE,
            look.accent,
        );
        self.hit(field, Action::FocusInput);
        self.hit(paste, Action::PasteCookies);

        let open = [body[0], field[1] + FIELD_H + GAP, body[2], BUTTON_H];

        button(
            canvas,
            &mut self.motion,
            look,
            open,
            ButtonStyle::Secondary,
            Some(icons::FOLDER),
            "Open cookie file",
        );
        self.hit(open, Action::PickCookieFile);

        let ready = !self.cookie_input.is_empty();

        self.draw_submit(canvas, look, "Sign in", ready, Action::BeginCookie, body);
    }

    fn draw_offline(&mut self, canvas: &mut Canvas, look: Look, body: Rect) {
        let end = draw_intro(
            canvas,
            "Offline account",
            "Works in singleplayer and on offline-mode servers. Up to 16 characters, no spaces.",
            body,
        );
        let field = [body[0], end + 8.0, body[2], FIELD_H];

        text_field(
            canvas,
            &mut self.motion,
            look,
            &self.offline_input,
            field,
            FieldStyle {
                placeholder: "Username",
                masked: false,
                trailing: 0.0,
            },
        );
        self.hit(field, Action::FocusInput);

        let ready = account::is_valid_name(self.offline_input.value().trim());

        self.draw_submit(canvas, look, "Add", ready, Action::AddOffline, body);
    }

    fn draw_submit(
        &mut self,
        canvas: &mut Canvas,
        look: Look,
        text: &'static str,
        ready: bool,
        act: Action,
        body: Rect,
    ) {
        let submit = bottom_button(body);
        let submit_look = if ready {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Disabled
        };

        button(
            canvas,
            &mut self.motion,
            look,
            submit,
            submit_look,
            None,
            text,
        );

        if ready {
            self.hit(submit, act);
        }
    }

    fn draw_code(
        &mut self,
        canvas: &mut Canvas,
        look: Look,
        code: String,
        link: String,
        body: Rect,
    ) {
        const CODE_H: f32 = 36.0;

        let [x, y, width, _] = body;
        let code_y = y + 30.0;

        let copy_link = [x + width - 16.0, y + 11.0, 16.0, 16.0];
        let link_icon = if self.was_copied(CopyTarget::Link) {
            icons::CHECK
        } else {
            icons::COPY
        };

        label(
            canvas,
            "Enter this code at",
            FontFace::Medium,
            7.5,
            x,
            y + 5.0,
            style::text_secondary(1.0),
        );
        fitted_label(
            canvas,
            &link,
            FontFace::Semibold,
            7.75,
            [x, y + 19.0],
            width - 20.0,
            look.accent,
        );
        icon_button(
            canvas,
            &mut self.motion,
            look,
            copy_link,
            link_icon,
            look.accent,
        );
        self.hit(copy_link, Action::Copy(CopyTarget::Link, link));

        canvas.fill(
            Fill::rect(x, code_y, width, CODE_H)
                .radius(style::CARD_RADIUS)
                .color(style::input_bg(1.0)),
        );
        centered_label(
            canvas,
            &code,
            FontFace::Semibold,
            18.0,
            [x + width * 0.5, code_y + CODE_H * 0.5],
            style::text_primary(1.0),
        );

        let waiting_y = code_y + CODE_H + 12.0;

        spinner(canvas, 8.0, [x + 4.0, waiting_y], style::text_muted(1.0));
        label(
            canvas,
            "Waiting for you to approve it",
            FontFace::Medium,
            7.5,
            x + 12.0,
            waiting_y,
            style::text_muted(1.0),
        );

        let [cancel, copy] = bottom_pair(body);
        let open = [x, cancel[1] - GAP - BUTTON_H, width, BUTTON_H];
        let copy_text = if self.was_copied(CopyTarget::Code) {
            "Copied"
        } else {
            "Copy code"
        };

        button(
            canvas,
            &mut self.motion,
            look,
            cancel,
            ButtonStyle::Secondary,
            None,
            "Cancel",
        );
        button(
            canvas,
            &mut self.motion,
            look,
            copy,
            ButtonStyle::Secondary,
            Some(icons::COPY),
            copy_text,
        );
        button(
            canvas,
            &mut self.motion,
            look,
            open,
            ButtonStyle::Primary,
            Some(icons::EXTERNAL_LINK),
            "Open in browser",
        );
        self.hit(open, Action::OpenSignIn);
        self.hit(cancel, Action::CancelSignIn);
        self.hit(copy, Action::Copy(CopyTarget::Code, code));
    }

    fn draw_busy(&mut self, canvas: &mut Canvas, look: Look, body: Rect) {
        let [x, y, width, height] = body;

        let center = [x + width * 0.5, y + (height - BUTTON_H) * 0.5];
        let cancel = bottom_button(body);

        spinner(canvas, 20.0, [center[0], center[1] - 10.0], look.accent);
        centered_label(
            canvas,
            "Signing in...",
            FontFace::Medium,
            8.0,
            [center[0], center[1] + 11.0],
            style::text_secondary(1.0),
        );
        button(
            canvas,
            &mut self.motion,
            look,
            cancel,
            ButtonStyle::Secondary,
            None,
            "Cancel",
        );
        self.hit(cancel, Action::CancelSignIn);
    }

    fn draw_error(&mut self, canvas: &mut Canvas, look: Look, message: &str, body: Rect) {
        let [x, y, width, _] = body;

        icon_tile(
            canvas,
            icons::TRIANGLE_ALERT,
            [x, y],
            26.0,
            style::danger(1.0),
        );
        label(
            canvas,
            "Sign-in failed",
            FontFace::Semibold,
            9.5,
            x + 34.0,
            y + 13.0,
            style::text_primary(1.0),
        );
        paragraph(canvas, &sentence(message), [x, y + 34.0], width, 4);

        let retry = bottom_button(body);
        let act = if self.tab == LoginKind::Microsoft {
            Action::BeginMicrosoft
        } else {
            Action::CancelSignIn
        };

        button(
            canvas,
            &mut self.motion,
            look,
            retry,
            ButtonStyle::Primary,
            Some(icons::REFRESH_CW),
            "Try again",
        );
        self.hit(retry, act);
    }
}

fn draw_nothing_selected(canvas: &mut Canvas, [x, y, width, height]: Rect) {
    let center = [x + width * 0.5, y + height * 0.5];

    icon(
        canvas,
        icons::USER,
        20.0,
        [center[0], center[1] - 20.0],
        style::text_muted(0.7),
    );
    centered_label(
        canvas,
        "Pick an account",
        FontFace::Semibold,
        9.5,
        [center[0], center[1] + 2.0],
        style::text_primary(1.0),
    );
    centered_label(
        canvas,
        "Double-click one on the left to play as it.",
        FontFace::Medium,
        7.5,
        [center[0], center[1] + 15.0],
        style::text_muted(1.0),
    );
}

fn draw_intro(canvas: &mut Canvas, title: &str, text: &str, [x, y, width, _]: Rect) -> f32 {
    label(
        canvas,
        title,
        FontFace::Semibold,
        9.5,
        x,
        y + 6.0,
        style::text_primary(1.0),
    );

    paragraph(canvas, text, [x, y + 16.0], width, 3)
}

fn entering([x, y, width, height]: Rect, progress: f32) -> Rect {
    [x, y + ENTRANCE_SHIFT * (1.0 - progress), width, height]
}

fn bottom_button([x, y, width, height]: Rect) -> Rect {
    [x, y + height - BUTTON_H, width, BUTTON_H]
}

fn bottom_pair(area: Rect) -> [Rect; 2] {
    let [x, y, width, height] = bottom_button(area);
    let half = (width - GAP) * 0.5;

    [[x, y, half, height], [x + half + GAP, y, half, height]]
}

fn clip([x, y, width, height]: Rect, bounds: Rect) -> Rect {
    let top = y.max(bounds[1]);
    let bottom = (y + height).min(bounds[1] + bounds[3]);

    [x, top, width, (bottom - top).max(0.0)]
}

fn sentence(message: &str) -> String {
    let mut characters = message.chars();

    characters.next().map_or_else(String::new, |first| {
        format!("{}{}.", first.to_uppercase(), characters.as_str())
    })
}
