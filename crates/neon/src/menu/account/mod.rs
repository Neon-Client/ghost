use motion::{Entrance, Motion};
use neon_ui::{Color, Key};

use crate::{
    account::{self, AuthPhase, LoginKind},
    menu::context::hovering,
    ui::{
        animation::{self, Animator, Ease},
        canvas::Canvas,
        clipboard,
        input::{Button, KeyEvent, MouseEvent, MouseState},
        notifications,
        text_box::TextBox,
    },
};

mod motion;
mod view;
mod widgets;

pub const OUTSIDE: [f32; 2] = [-1.0, -1.0];

const COPIED_MS: u64 = 1500;
const DOUBLE_CLICK_MS: u64 = 400;
const SCROLL_STEP: f32 = 24.0;

type Rect = [f32; 4];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Remove(u64),
    Add,
    Active(u64),
    NothingSelected,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Entry(LoginKind),
    Busy,
    Code,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CopyTarget {
    Code,
    Link,
}

#[derive(Clone)]
enum Action {
    Close,
    ShowAdd,
    ClickAccount(u64, LoginKind, bool),
    Login(u64),
    AskRemove(u64),
    ConfirmRemove(u64),
    KeepAccount,
    SignInAgain(LoginKind),
    ShowTab(LoginKind),
    FocusInput,
    PasteCookies,
    PickCookieFile,
    OpenSignIn,
    Copy(CopyTarget, String),
    BeginMicrosoft,
    BeginCookie,
    AddOffline,
    CancelSignIn,
}

struct Hit {
    rect: Rect,
    action: Action,
}

pub struct AccountSwitcher {
    open: bool,
    adding: bool,
    signing_in: bool,
    tab: LoginKind,
    selected: Option<u64>,
    last_click: Option<(u64, u64)>,
    remove_target: Option<u64>,
    offline_input: TextBox,
    cookie_input: TextBox,
    copied: Option<(CopyTarget, u64)>,
    pressed: bool,
    motion: Motion,
    page: Entrance<Page>,
    form: Entrance<Form>,
    window: Rect,
    list: Rect,
    hits: Vec<Hit>,
    appear: Animator,
    scroll_y: f32,
    target_scroll_y: f32,
    last_scroll_time: u64,
    scrollbar_anim: Animator,
}

impl AccountSwitcher {
    pub fn new() -> Self {
        Self {
            open: false,
            adding: false,
            signing_in: false,
            tab: LoginKind::Microsoft,
            selected: None,
            last_click: None,
            remove_target: None,
            offline_input: TextBox::default(),
            cookie_input: TextBox::default(),
            copied: None,
            pressed: false,
            motion: Motion::default(),
            page: Entrance::new(),
            form: Entrance::new(),
            window: [0.0; 4],
            list: [0.0; 4],
            hits: Vec::new(),
            appear: Animator::new(220.0, Ease::CubicOut),
            scroll_y: 0.0,
            target_scroll_y: 0.0,
            last_scroll_time: 0,
            scrollbar_anim: Animator::linear(170.0),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_focused(&self) -> bool {
        self.offline_input.focused() || self.cookie_input.focused()
    }

    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            self.pressed = false;
            self.motion.reset();
            self.last_click = None;
            self.remove_target = None;
            self.adding = account::is_busy() || account::snapshot().accounts.is_empty();
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.remove_target = None;
        self.unfocus();
    }

    pub fn render(
        &mut self,
        canvas: &mut Canvas,
        accent: Color,
        mouse: [f32; 2],
        viewport: [f32; 2],
    ) {
        self.intake();

        let visibility = self.appear.set(self.open).update().get();

        if !self.open && visibility <= 0.01 {
            return;
        }

        self.follow_sign_in();
        self.window = view::centered_window(viewport);
        self.draw(canvas, accent, mouse, viewport, visibility);
    }

    fn intake(&mut self) {
        let Some(dropped) = account::take_drop() else {
            return;
        };

        match dropped {
            account::DroppedCookies::Ready(cookies) => {
                if !self.open {
                    self.open = true;
                    self.pressed = false;
                    self.motion.reset();
                }

                if !account::is_busy() {
                    account::cancel_auth();
                }

                self.remove_target = None;
                self.adding = true;
                self.tab = LoginKind::Cookie;

                self.cookie_input.set_value(&cookies);
            }

            account::DroppedCookies::NoCookies => {
                notifications::error("Accounts", "No login.live.com cookies in that file");
            }

            account::DroppedCookies::Unreadable(kind) => {
                let message = match kind {
                    std::io::ErrorKind::PermissionDenied => "That file could not be opened",
                    _ => "That file could not be read",
                };

                notifications::error("Accounts", message);
            }
        }
    }

    pub fn on_mouse(&mut self, event: &MouseEvent) {
        let point = event.position();

        match event.state {
            MouseState::Scroll => {
                if contains(self.list, point) {
                    self.target_scroll_y -= event.scroll * SCROLL_STEP;
                    self.last_scroll_time = animation::millis();
                }
            }

            MouseState::Released => self.pressed = false,

            MouseState::Click if event.clicked(Button::Left) => {
                self.pressed = true;
                self.unfocus();
                self.press(point);
            }

            MouseState::Click => {}
        }
    }

    pub fn on_key(&mut self, event: &KeyEvent) {
        let escape = matches!(
            event,
            KeyEvent::Key {
                key: Key::Escape,
                ..
            }
        );

        if !self.is_focused() {
            if escape {
                self.close();
            }

            return;
        }

        if escape {
            self.unfocus();

            return;
        }

        let cookie = self.cookie_input.focused();
        let field = if cookie {
            &mut self.cookie_input
        } else {
            &mut self.offline_input
        };

        match event {
            KeyEvent::Key {
                key: Key::Enter, ..
            } => self.run(if cookie {
                Action::BeginCookie
            } else {
                Action::AddOffline
            }),

            KeyEvent::Key { key, modifiers } => {
                field.key_pressed(*key, *modifiers);
            }

            KeyEvent::Char(character) => {
                field.char_typed(*character);
            }

            KeyEvent::Paste(text) if cookie => match account::cookie_header(text) {
                Some(cookies) => {
                    field.clear();
                    field.paste(&cookies);
                }

                None => notifications::error("Accounts", "No login.live.com cookies found"),
            },

            KeyEvent::Paste(text) => {
                field.paste(text);
            }
        }
    }

    fn unfocus(&mut self) {
        self.offline_input.set_focused(false);
        self.cookie_input.set_focused(false);
    }

    fn follow_sign_in(&mut self) {
        let phase = account::auth_phase();
        let busy = matches!(phase, AuthPhase::Starting | AuthPhase::AwaitingCode { .. });

        if self.signing_in && matches!(phase, AuthPhase::Idle) {
            self.adding = false;
            self.selected = None;
        }

        if busy && let Some(kind) = account::auth_kind() {
            self.tab = kind;
        }

        self.signing_in = busy;
    }

    fn press(&mut self, point: [f32; 2]) {
        let pressed = self
            .hits
            .iter()
            .rev()
            .find(|hit| contains(hit.rect, point))
            .map(|hit| hit.action.clone());

        if let Some(act) = pressed {
            self.run(act);
        } else if !contains(self.window, point) {
            self.close();
        }
    }

    fn run(&mut self, act: Action) {
        match act {
            Action::Close => self.close(),

            Action::ShowAdd => {
                self.adding = true;
                self.remove_target = None;
                self.last_click = None;
            }

            Action::ClickAccount(id, kind, needs_reauth) => {
                let now = animation::millis();
                let double_click = self.last_click.is_some_and(|(last_id, at)| {
                    last_id == id && now.saturating_sub(at) <= DOUBLE_CLICK_MS
                });

                self.selected = Some(id);
                self.adding = false;
                self.remove_target = None;

                if double_click {
                    self.last_click = None;

                    if needs_reauth {
                        self.run(Action::SignInAgain(kind));
                    } else {
                        account::select(id);
                    }
                } else {
                    self.last_click = Some((id, now));
                }
            }

            Action::Login(id) => {
                account::select(id);
                self.selected = Some(id);
                self.adding = false;
                self.remove_target = None;
            }

            Action::AskRemove(id) => self.remove_target = Some(id),

            Action::ConfirmRemove(id) => {
                account::remove(id);

                if self.selected == Some(id) {
                    self.selected = None;
                }

                self.remove_target = None;
            }

            Action::KeepAccount => self.remove_target = None,

            Action::SignInAgain(kind) => {
                self.adding = true;

                if account::is_busy() {
                    return;
                }

                self.tab = kind;

                if kind == LoginKind::Microsoft {
                    account::begin_microsoft();
                }
            }

            Action::ShowTab(kind) => {
                self.tab = kind;
                self.offline_input.set_focused(kind == LoginKind::Offline);
            }

            Action::FocusInput => self.focus_input(),

            Action::PasteCookies => {
                self.focus_input();
                clipboard::request_paste();
            }

            Action::PickCookieFile => account::pick_file(),
            Action::OpenSignIn => account::open_sign_in(),

            Action::Copy(target, text) => {
                clipboard::copy(text);
                self.copied = Some((target, animation::millis()));
            }

            Action::BeginMicrosoft => account::begin_microsoft(),

            Action::BeginCookie => {
                let cookies = self.cookie_input.value();

                if cookies.trim().is_empty() {
                    return;
                }

                account::begin_cookie(cookies);
                self.cookie_input.clear();
                self.unfocus();
            }

            Action::AddOffline => {
                let name = self.offline_input.value();

                if !account::is_valid_name(name.trim()) {
                    return;
                }

                account::add_offline(&name);
                self.offline_input.clear();
                self.unfocus();
                self.adding = false;
                self.selected = None;
            }

            Action::CancelSignIn => {
                account::cancel_auth();
                self.signing_in = false;
            }
        }
    }

    fn focus_input(&mut self) {
        match self.tab {
            LoginKind::Microsoft => {}
            LoginKind::Cookie => self.cookie_input.set_focused(true),
            LoginKind::Offline => self.offline_input.set_focused(true),
        }
    }

    fn was_copied(&self, target: CopyTarget) -> bool {
        self.copied.is_some_and(|(copied, at)| {
            copied == target && animation::millis().saturating_sub(at) < COPIED_MS
        })
    }
}

fn contains(rect: Rect, point: [f32; 2]) -> bool {
    rect[2] > 0.0 && hovering(point[0], point[1], rect[0], rect[1], rect[2], rect[3])
}
