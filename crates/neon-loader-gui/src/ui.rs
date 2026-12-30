use std::{
    collections::HashMap,
    f32::consts::TAU,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use neon_loader::{LoaderError, MinecraftProcess};
use neon_ui::{Align2, Color, FontId, Painter, Pos2, Radii, Rect, RectStyle, pos2, vec2};
use neon_ui_render::{Primitive, PrimitiveKind};
use parking_lot::Mutex;

use crate::font::{self, FontFace, ICON_CHECK, ICON_POWER, ICON_REFRESH, ICON_X};

pub const WINDOW_WIDTH: f32 = 340.0;
pub const WINDOW_HEIGHT: f32 = 96.0;

const ACCENT: Color = Color::rgb(244, 146, 246);
const WINDOW_RADIUS: f32 = 14.0;
const HEADER_HEIGHT: f32 = 40.0;
const PAD: f32 = 14.0;
const ROW_HEIGHT: f32 = 34.0;
const ROW_GAP: f32 = 6.0;
const LIST_PAD: f32 = 6.0;
const MAX_VISIBLE_ROWS: usize = 4;
const ACTION_HEIGHT: f32 = 36.0;
const ICON_BTN_SIZE: f32 = 36.0;
const BTN_GAP: f32 = PAD;
const AUTO_REFRESH: Duration = Duration::from_secs(2);
const STATUS_HOLD: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAction {
    None,
    Drag,
    Minimize,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatusKind {
    Idle,
    Working,
    Success,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PressedTarget {
    None,
    Inject,
    Refresh,
    Unload,
}

struct SharedState {
    processes: Vec<MinecraftProcess>,
    busy: bool,
    status_kind: StatusKind,
    status_text: String,
    status_at: Instant,
    scanning: bool,
}

struct AnimState {
    last_frame: Instant,
    opened_at: Instant,
    min_hover: f32,
    close_hover: f32,
    inject_hover: f32,
    inject_press: f32,
    inject_enabled: f32,
    refresh_hover: f32,
    refresh_press: f32,
    refresh_angle: f32,
    refresh_target: f32,
    unload_hover: f32,
    unload_press: f32,
    unload_reveal: f32,
    list_reveal: f32,
    header_status: f32,
    working_phase: f32,
    pulse_phase: f32,
    row_hover: HashMap<i32, f32>,
    row_select: HashMap<i32, f32>,
    active: bool,
}

impl AnimState {
    fn new() -> Self {
        let now = Instant::now();

        Self {
            last_frame: now,
            opened_at: now,
            min_hover: 0.0,
            close_hover: 0.0,
            inject_hover: 0.0,
            inject_press: 0.0,
            inject_enabled: 0.0,
            refresh_hover: 0.0,
            refresh_press: 0.0,
            refresh_angle: 0.0,
            refresh_target: 0.0,
            unload_hover: 0.0,
            unload_press: 0.0,
            unload_reveal: 0.0,
            list_reveal: 0.0,
            header_status: 0.0,
            working_phase: 0.0,
            pulse_phase: 0.0,
            row_hover: HashMap::new(),
            row_select: HashMap::new(),
            active: true,
        }
    }

    fn trigger_refresh_spin(&mut self) {
        let next_turn = ((self.refresh_angle / TAU).floor() + 1.0) * TAU;

        self.refresh_target = self.refresh_target.max(next_turn);
        self.active = true;
    }
}

pub struct LoaderUi {
    state: Arc<Mutex<SharedState>>,
    selected_pid: Option<i32>,
    accent: Color,
    last_refresh: Instant,
    mouse: [f32; 2],
    pressed: PressedTarget,
    anim: AnimState,
}

impl LoaderUi {
    pub fn new() -> Self {
        let state = Arc::new(Mutex::new(SharedState {
            processes: Vec::new(),
            busy: false,
            status_kind: StatusKind::Idle,
            status_text: "Scanning for Minecraft...".to_owned(),
            status_at: Instant::now(),
            scanning: false,
        }));

        let mut ui = Self {
            state,
            selected_pid: None,
            accent: ACCENT,
            last_refresh: Instant::now() - AUTO_REFRESH,
            mouse: [-1.0, -1.0],
            pressed: PressedTarget::None,
            anim: AnimState::new(),
        };

        ui.spawn_refresh(false);

        ui
    }

    pub fn update_mouse(&mut self, x: f32, y: f32) {
        self.mouse = [x, y];
        self.anim.active = true;
    }

    pub fn mouse(&self) -> [f32; 2] {
        self.mouse
    }

    pub fn desired_height(&self) -> f32 {
        let count = self.state.lock().processes.len();

        if count > 0 {
            HEADER_HEIGHT + 4.0 + list_height(count) + PAD + ACTION_HEIGHT + PAD
        } else {
            WINDOW_HEIGHT
        }
    }

    pub fn is_animating(&self) -> bool {
        self.anim.active
    }

    pub fn on_mouse_down(&mut self, x: f32, y: f32, width: f32, height: f32) -> WindowAction {
        self.mouse = [x, y];
        self.anim.active = true;

        let close_rect = close_button_rect(width);
        let min_rect = minimize_button_rect(width);

        if hit(close_rect, x, y) {
            return WindowAction::Close;
        }

        if hit(min_rect, x, y) {
            return WindowAction::Minimize;
        }

        if y <= HEADER_HEIGHT {
            return WindowAction::Drag;
        }

        let (processes, busy) = {
            let state = self.state.lock();

            (state.processes.clone(), state.busy)
        };

        let show_list = !processes.is_empty();

        if show_list {
            let list_rect = list_area_rect(width, processes.len());

            if hit(list_rect, x, y) {
                for (index, process) in processes.iter().take(MAX_VISIBLE_ROWS).enumerate() {
                    let row = row_rect(list_rect, index);

                    if hit(row, x, y) {
                        self.selected_pid = Some(process.pid);

                        return WindowAction::None;
                    }
                }
            }
        }

        let selected = self
            .selected_pid
            .and_then(|pid| processes.iter().find(|p| p.pid == pid))
            .or_else(|| processes.first());
        let loaded = selected.is_some_and(|p| p.loaded);
        let (inject_rect, refresh_rect, unload_rect) =
            action_button_rects(width, height, loaded, self.anim.unload_reveal);

        if hit(refresh_rect, x, y) {
            self.pressed = PressedTarget::Refresh;
            self.spawn_refresh(true);

            return WindowAction::None;
        }

        if busy {
            return WindowAction::None;
        }

        let Some(target) = selected else {
            return WindowAction::None;
        };

        if hit(inject_rect, x, y) {
            self.pressed = PressedTarget::Inject;
            self.spawn_inject(target.pid);

            return WindowAction::None;
        }

        if loaded && hit(unload_rect, x, y) {
            self.pressed = PressedTarget::Unload;
            self.spawn_unload(target.pid);

            return WindowAction::None;
        }

        WindowAction::None
    }

    pub fn on_mouse_up(&mut self) {
        self.pressed = PressedTarget::None;
        self.anim.active = true;
    }

    pub fn tick(&mut self) {
        if self.last_refresh.elapsed() >= AUTO_REFRESH {
            self.spawn_refresh(false);
        }
    }

    pub fn render(&mut self, painter: &mut Painter<'_>, width: f32, height: f32, scale: f32) {
        self.tick();

        let (processes, busy, status_kind, status_text) = {
            let mut state = self.state.lock();

            if state.status_kind == StatusKind::Success && state.status_at.elapsed() >= STATUS_HOLD
            {
                state.status_kind = StatusKind::Idle;

                if state.processes.is_empty() {
                    state.status_text = "Waiting for Minecraft...".to_owned();
                }
            }

            (
                state.processes.clone(),
                state.busy,
                state.status_kind,
                state.status_text.clone(),
            )
        };

        if let Some(pid) = self.selected_pid
            && !processes.iter().any(|p| p.pid == pid)
        {
            self.selected_pid = None;
        }

        if self.selected_pid.is_none()
            && let Some(first) = processes.first()
        {
            self.selected_pid = Some(first.pid);
        }

        let selected = self
            .selected_pid
            .and_then(|pid| processes.iter().find(|p| p.pid == pid));
        let loaded = selected.is_some_and(|p| p.loaded);
        let compatible = selected.and_then(|p| p.version).is_some();

        let (status_kind, status_text) =
            if status_kind == StatusKind::Idle && selected.is_some() && !compatible {
                (StatusKind::Error, "Unsupported version".to_owned())
            } else {
                (status_kind, status_text)
            };

        let show_list = !processes.is_empty();
        let show_header_status = status_kind != StatusKind::Idle || processes.is_empty();

        let enabled = selected.is_some() && compatible && !busy;

        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.anim.last_frame)
            .as_secs_f32()
            .clamp(0.001, 0.05);

        self.anim.last_frame = now;

        let intro_t = (now
            .saturating_duration_since(self.anim.opened_at)
            .as_secs_f32()
            / 0.28)
            .clamp(0.0, 1.0);
        let intro = ease_out_cubic(intro_t);
        let intro_shift = (1.0 - intro) * 6.0;

        let min_rect = minimize_button_rect(width);
        let close_rect = close_button_rect(width);
        let min_hovered = hit(min_rect, self.mouse[0], self.mouse[1]);
        let close_hovered = hit(close_rect, self.mouse[0], self.mouse[1]);

        let (inject_rect, refresh_rect, unload_rect) =
            action_button_rects(width, height, loaded, self.anim.unload_reveal);
        let inject_hovered = enabled && hit(inject_rect, self.mouse[0], self.mouse[1]);
        let refresh_hovered = hit(refresh_rect, self.mouse[0], self.mouse[1]);
        let unload_hovered = loaded && !busy && hit(unload_rect, self.mouse[0], self.mouse[1]);

        let mut animating = intro_t < 1.0;

        animating |= step_smooth(&mut self.anim.min_hover, bool_f(min_hovered), 16.0, dt);
        animating |= step_smooth(&mut self.anim.close_hover, bool_f(close_hovered), 16.0, dt);
        animating |= step_smooth(
            &mut self.anim.inject_hover,
            bool_f(inject_hovered),
            14.0,
            dt,
        );
        animating |= step_smooth(
            &mut self.anim.inject_press,
            bool_f(self.pressed == PressedTarget::Inject),
            24.0,
            dt,
        );
        animating |= step_smooth(&mut self.anim.inject_enabled, bool_f(enabled), 12.0, dt);
        animating |= step_smooth(
            &mut self.anim.refresh_hover,
            bool_f(refresh_hovered),
            16.0,
            dt,
        );
        animating |= step_smooth(
            &mut self.anim.refresh_press,
            bool_f(self.pressed == PressedTarget::Refresh),
            24.0,
            dt,
        );
        animating |= step_smooth(
            &mut self.anim.unload_hover,
            bool_f(unload_hovered),
            16.0,
            dt,
        );
        animating |= step_smooth(
            &mut self.anim.unload_press,
            bool_f(self.pressed == PressedTarget::Unload),
            24.0,
            dt,
        );
        animating |= step_smooth(&mut self.anim.unload_reveal, bool_f(loaded), 14.0, dt);
        animating |= step_smooth(&mut self.anim.list_reveal, bool_f(show_list), 14.0, dt);
        animating |= step_smooth(
            &mut self.anim.header_status,
            bool_f(show_header_status),
            14.0,
            dt,
        );

        if (self.anim.refresh_target - self.anim.refresh_angle).abs() > 0.01 {
            self.anim.refresh_angle =
                smooth(self.anim.refresh_angle, self.anim.refresh_target, 9.0, dt);
            animating = true;
        } else {
            self.anim.refresh_angle = 0.0;
            self.anim.refresh_target = 0.0;
        }

        if busy {
            self.anim.working_phase = (self.anim.working_phase + dt * 1.35) % 1.0;
            animating = true;
        } else {
            self.anim.working_phase = 0.0;
        }

        let needs_pulse = busy || (processes.is_empty() && status_kind == StatusKind::Idle);

        if needs_pulse {
            self.anim.pulse_phase = (self.anim.pulse_phase + dt * 2.6) % TAU;
            animating = true;
        }

        if show_list {
            let list_rect = list_area_rect(width, processes.len());

            self.anim
                .row_hover
                .retain(|pid, _| processes.iter().any(|p| p.pid == *pid));
            self.anim
                .row_select
                .retain(|pid, _| processes.iter().any(|p| p.pid == *pid));

            for (index, process) in processes.iter().take(MAX_VISIBLE_ROWS).enumerate() {
                let row = row_rect(list_rect, index);
                let hovered = hit(row, self.mouse[0], self.mouse[1]);
                let is_selected = self.selected_pid == Some(process.pid);

                let hover_val = self.anim.row_hover.entry(process.pid).or_insert(0.0);
                let select_val = self
                    .anim
                    .row_select
                    .entry(process.pid)
                    .or_insert(bool_f(is_selected));

                animating |= step_smooth(hover_val, bool_f(hovered), 16.0, dt);
                animating |= step_smooth(select_val, bool_f(is_selected), 14.0, dt);
            }
        }

        self.anim.active = animating;

        let (inject_rect, refresh_rect, unload_rect) =
            action_button_rects(width, height, loaded, self.anim.unload_reveal);

        let s = |v: f32| v * scale;
        let rect = |r: Rect| {
            Rect::from_min_max(
                pos2(r.min.x * scale, r.min.y * scale),
                pos2(r.max.x * scale, r.max.y * scale),
            )
        };
        let fade = |c: Color, alpha_mul: f32| scale_alpha(c, alpha_mul);

        let bg = Color::rgb(17, 17, 20);
        let border = Color::rgba(255, 255, 255, 20);
        let window_rect = Rect::from_min_size(pos2(0.5, 0.5), vec2(width - 1.0, height - 1.0));

        painter.rect(
            rect(window_rect),
            &RectStyle::filled(bg, radii(s(WINDOW_RADIUS))).outlined(border, s(1.0)),
        );

        let glow_rect = Rect::from_min_size(pos2(0.5, 0.5), vec2(width - 1.0, 56.0));

        painter.rect(
            rect(glow_rect),
            &RectStyle::filled(
                with_alpha(self.accent, (14.0 * intro) as u8),
                Radii([s(WINDOW_RADIUS), s(WINDOW_RADIUS), 0.0, 0.0]),
            )
            .gradient(with_alpha(self.accent, 0), vec2(0.0, 1.0)),
        );

        draw_logo(
            painter,
            s(PAD),
            s(11.0 + intro_shift * 0.4),
            s(18.0),
            fade(self.accent, intro),
        );

        painter.text(
            pos2(s(PAD + 25.0), s(HEADER_HEIGHT * 0.5 + intro_shift * 0.4)),
            Align2::LEFT_CENTER,
            "Neon",
            font_id(s(14.0), FontFace::Semibold),
            fade(Color::WHITE, intro),
        );

        if show_header_status && self.anim.header_status > 0.01 {
            let st_alpha = intro * self.anim.header_status;
            let st_y = HEADER_HEIGHT * 0.5 + intro_shift * 0.4;
            let right_x = min_rect.min.x - 10.0;
            let (st_color, st_icon, st_label) = match status_kind {
                StatusKind::Working => (self.accent, None, status_text.as_str()),
                StatusKind::Success => (
                    Color::rgb(78, 214, 128),
                    Some(ICON_CHECK),
                    status_text.as_str(),
                ),
                StatusKind::Error => (Color::rgb(238, 92, 92), Some(ICON_X), status_text.as_str()),
                StatusKind::Idle => (
                    Color::rgba(165, 165, 180, 200),
                    None,
                    "Waiting for Minecraft...",
                ),
            };
            let text_font = font_id(s(11.0), FontFace::Medium);

            let text_w = painter.measure(st_label, text_font).x / scale;

            painter.text(
                pos2(s(right_x), s(st_y)),
                Align2::RIGHT_CENTER,
                st_label,
                text_font,
                fade(st_color, st_alpha),
            );

            let icon_x = right_x - text_w - 8.0;

            if let Some(icon) = st_icon {
                painter.text(
                    pos2(s(icon_x), s(st_y)),
                    Align2::CENTER_CENTER,
                    icon,
                    font_id(s(10.5), FontFace::Icons),
                    fade(st_color, st_alpha),
                );
            } else {
                let pulse = 0.5 + 0.5 * self.anim.pulse_phase.sin();

                painter.circle_filled(
                    pos2(s(icon_x), s(st_y)),
                    s(2.5 + pulse * 2.5),
                    with_alpha(st_color, ((1.0 - pulse) * 85.0 * st_alpha) as u8),
                );
                painter.circle_filled(pos2(s(icon_x), s(st_y)), s(2.5), fade(st_color, st_alpha));
            }
        }

        if self.anim.min_hover > 0.01 {
            painter.rect_filled(
                rect(min_rect),
                radii(s(6.0)),
                Color::rgba(255, 255, 255, (18.0 * self.anim.min_hover) as u8),
            );
        }

        let min_color = lerp_color(
            Color::rgba(180, 180, 192, 165),
            Color::WHITE,
            self.anim.min_hover,
        );

        painter.rect_filled(
            Rect::from_center_size(
                pos2(s(min_rect.center().x), s(min_rect.center().y + 1.0)),
                vec2(s(9.0), s(1.4)),
            ),
            radii(s(0.7)),
            fade(min_color, intro),
        );

        if self.anim.close_hover > 0.01 {
            painter.rect_filled(
                rect(close_rect),
                radii(s(6.0)),
                Color::rgba(235, 82, 82, (52.0 * self.anim.close_hover) as u8),
            );
        }

        let close_color = lerp_color(
            Color::rgba(180, 180, 192, 165),
            Color::rgb(240, 96, 96),
            self.anim.close_hover,
        );

        painter.text(
            pos2(s(close_rect.center().x), s(close_rect.center().y)),
            Align2::CENTER_CENTER,
            ICON_X,
            font_id(s(11.5), FontFace::Icons),
            fade(close_color, intro),
        );

        if show_list && self.anim.list_reveal > 0.01 {
            let list_alpha = intro * self.anim.list_reveal;
            let slide = (1.0 - self.anim.list_reveal) * 8.0 + intro_shift;
            let list_rect = list_area_rect(width, processes.len());

            let shifted_list = list_rect.translate(vec2(0.0, slide));

            painter.rect(
                rect(shifted_list),
                &RectStyle::filled(
                    Color::rgba(255, 255, 255, (7.0 * list_alpha) as u8),
                    radii(s(10.0)),
                )
                .outlined(
                    Color::rgba(255, 255, 255, (12.0 * list_alpha) as u8),
                    s(1.0),
                ),
            );

            let previous_clip = painter.clip_rect();

            painter.set_clip_rect(rect(shifted_list));

            for (index, process) in processes.iter().take(MAX_VISIBLE_ROWS).enumerate() {
                let row = row_rect(shifted_list, index);
                let hover_t = self
                    .anim
                    .row_hover
                    .get(&process.pid)
                    .copied()
                    .unwrap_or(0.0);
                let select_t = self
                    .anim
                    .row_select
                    .get(&process.pid)
                    .copied()
                    .unwrap_or(0.0);

                let base_bg = lerp_color(
                    Color::rgba(255, 255, 255, 0),
                    Color::rgba(255, 255, 255, 12),
                    hover_t,
                );
                let row_bg = lerp_color(base_bg, with_alpha(self.accent, 28), select_t);

                let mut style = RectStyle::filled(fade(row_bg, list_alpha), radii(s(7.0)));

                if select_t > 0.02 {
                    style = style.outlined(
                        with_alpha(self.accent, (145.0 * select_t * list_alpha) as u8),
                        s(1.0),
                    );
                }

                painter.rect(rect(row), &style);

                let dot_color = if process.loaded {
                    Color::rgb(78, 214, 128)
                } else if process.version.is_none() {
                    Color::rgb(230, 170, 70)
                } else {
                    lerp_color(Color::rgba(145, 145, 160, 140), self.accent, select_t)
                };

                painter.circle_filled(
                    pos2(s(row.min.x + 13.0), s(row.center().y)),
                    s(3.0 + 0.5 * select_t),
                    fade(dot_color, list_alpha),
                );

                painter.text(
                    pos2(s(row.min.x + 24.0), s(row.center().y)),
                    Align2::LEFT_CENTER,
                    &process.label,
                    font_id(s(12.0), FontFace::Semibold),
                    fade(
                        lerp_color(Color::rgba(220, 220, 230, 225), Color::WHITE, select_t),
                        list_alpha,
                    ),
                );
            }

            painter.set_clip_rect(previous_clip);
        }

        let inject_draw = inject_rect
            .translate(vec2(0.0, intro_shift))
            .shrink(self.anim.inject_press * 1.2);

        let inject_label = if busy {
            "Working..."
        } else if loaded {
            "Reinject"
        } else {
            "Inject"
        };

        let disabled_fill = Color::rgba(255, 255, 255, 12);
        let active_fill = lerp_color(
            self.accent,
            brighten(self.accent, 1.12),
            self.anim.inject_hover,
        );

        let inject_fill = lerp_color(disabled_fill, active_fill, self.anim.inject_enabled);
        let inject_grad_end = lerp_color(
            Color::rgba(255, 255, 255, 9),
            darken(active_fill, 0.84),
            self.anim.inject_enabled,
        );
        let shadow_alpha =
            ((65.0 + 45.0 * self.anim.inject_hover) * self.anim.inject_enabled * intro) as u8;

        painter.rect(
            rect(inject_draw),
            &RectStyle::filled(fade(inject_fill, intro), radii(s(9.0)))
                .gradient(fade(inject_grad_end, intro), vec2(0.0, 1.0))
                .shadowed(with_alpha(self.accent, shadow_alpha), s(12.0)),
        );

        if busy {
            let previous_clip = painter.clip_rect();

            painter.set_clip_rect(rect(inject_draw));

            let sweep_w = inject_draw.width() * 0.45;
            let sweep_x = inject_draw.min.x - sweep_w
                + (inject_draw.width() + sweep_w * 2.0) * self.anim.working_phase;

            let sweep_rect = Rect::from_min_size(
                pos2(sweep_x, inject_draw.min.y),
                vec2(sweep_w, inject_draw.height()),
            );

            painter.rect(
                rect(sweep_rect),
                &RectStyle::filled(Color::rgba(255, 255, 255, 0), radii(0.0))
                    .gradient(Color::rgba(255, 255, 255, 36), vec2(1.0, 0.0)),
            );

            painter.set_clip_rect(previous_clip);
        }

        let inject_text_color = lerp_color(
            Color::rgba(190, 190, 205, 115),
            Color::WHITE,
            self.anim.inject_enabled,
        );

        painter.text(
            pos2(s(inject_draw.center().x), s(inject_draw.center().y)),
            Align2::CENTER_CENTER,
            inject_label,
            font_id(s(12.5), FontFace::Semibold),
            fade(inject_text_color, intro),
        );

        let refresh_draw = refresh_rect
            .translate(vec2(0.0, intro_shift))
            .shrink(self.anim.refresh_press * 1.2);
        let refresh_bg = lerp_color(
            Color::rgba(255, 255, 255, 11),
            Color::rgba(255, 255, 255, 22),
            self.anim.refresh_hover,
        );
        let refresh_border = lerp_color(
            Color::rgba(255, 255, 255, 14),
            Color::rgba(255, 255, 255, 34),
            self.anim.refresh_hover,
        );

        painter.rect(
            rect(refresh_draw),
            &RectStyle::filled(fade(refresh_bg, intro), radii(s(9.0)))
                .outlined(fade(refresh_border, intro), s(1.0)),
        );

        let refresh_spinning = (self.anim.refresh_target - self.anim.refresh_angle).abs() > 0.01;
        let refresh_icon_color = lerp_color(
            Color::rgba(195, 195, 210, 195),
            Color::WHITE,
            self.anim
                .refresh_hover
                .max(if refresh_spinning { 0.85 } else { 0.0 }),
        );

        draw_rotated_icon(
            painter,
            pos2(s(refresh_draw.center().x), s(refresh_draw.center().y)),
            ICON_REFRESH,
            s(14.0),
            self.anim.refresh_angle,
            fade(refresh_icon_color, intro),
        );

        if self.anim.unload_reveal > 0.02 {
            let u_alpha = intro * self.anim.unload_reveal;
            let unload_draw = unload_rect
                .translate(vec2(0.0, intro_shift))
                .shrink(self.anim.unload_press * 1.2);
            let unload_bg = Color::rgba(
                235,
                82,
                82,
                ((26.0 + 28.0 * self.anim.unload_hover) * u_alpha) as u8,
            );
            let unload_border = Color::rgba(
                235,
                82,
                82,
                ((90.0 + 95.0 * self.anim.unload_hover) * u_alpha) as u8,
            );

            painter.rect(
                rect(unload_draw),
                &RectStyle::filled(unload_bg, radii(s(9.0))).outlined(unload_border, s(1.0)),
            );

            painter.text(
                pos2(s(unload_draw.center().x), s(unload_draw.center().y)),
                Align2::CENTER_CENTER,
                ICON_POWER,
                font_id(s(13.5), FontFace::Icons),
                fade(Color::rgb(240, 94, 94), u_alpha),
            );
        }
    }

    fn spawn_refresh(&mut self, manual: bool) {
        self.last_refresh = Instant::now();

        if manual {
            self.anim.trigger_refresh_spin();
        }

        {
            let mut state = self.state.lock();

            if state.scanning {
                return;
            }

            state.scanning = true;
        }

        let state = Arc::clone(&self.state);

        thread::spawn(move || {
            let result = neon_loader::list_minecraft();
            let mut state = state.lock();

            state.scanning = false;

            match result {
                Ok(processes) => {
                    let count = processes.len();

                    state.processes = processes;

                    if !state.busy && state.status_kind == StatusKind::Idle {
                        state.status_text = if count == 0 {
                            "Waiting for Minecraft...".to_owned()
                        } else if count == 1 {
                            "Ready to inject".to_owned()
                        } else {
                            format!("{count} instances detected")
                        };
                    }
                }

                Err(error) => {
                    state.status_kind = StatusKind::Error;
                    state.status_text = error.to_string();
                }
            }
        });
    }

    fn spawn_inject(&mut self, pid: i32) {
        {
            let mut state = self.state.lock();

            if state.busy {
                return;
            }

            state.busy = true;
            state.status_kind = StatusKind::Working;
            state.status_text = "Injecting...".to_owned();
            state.status_at = Instant::now();
        }

        let state = Arc::clone(&self.state);

        thread::spawn(move || {
            let outcome =
                find_library(&state).and_then(|library| neon_loader::load_into(pid, &library));
            let refreshed = neon_loader::list_minecraft().ok();
            let mut state = state.lock();

            state.busy = false;
            state.status_at = Instant::now();

            if let Some(processes) = refreshed {
                state.processes = processes;
            }

            match outcome {
                Ok(_handle) => {
                    state.status_kind = StatusKind::Success;
                    state.status_text = "Loaded".to_owned();
                }

                Err(error) => {
                    log::error!("Inject failed: {error}");
                    state.status_kind = StatusKind::Error;
                    state.status_text = error.to_string();
                }
            }
        });
    }

    fn spawn_unload(&mut self, pid: i32) {
        {
            let mut state = self.state.lock();

            if state.busy {
                return;
            }

            state.busy = true;
            state.status_kind = StatusKind::Working;
            state.status_text = "Unloading...".to_owned();
            state.status_at = Instant::now();
        }

        let state = Arc::clone(&self.state);

        thread::spawn(move || {
            let outcome = neon_loader::unload_from(pid);
            let refreshed = neon_loader::list_minecraft().ok();
            let mut state = state.lock();

            state.busy = false;
            state.status_at = Instant::now();

            if let Some(processes) = refreshed {
                state.processes = processes;
            }

            match outcome {
                Ok(()) => {
                    state.status_kind = StatusKind::Success;
                    state.status_text = "Unloaded".to_owned();
                }

                Err(error) => {
                    log::error!("Unload failed: {error}");
                    state.status_kind = StatusKind::Error;
                    state.status_text = "Failed to unload".to_owned();
                }
            }
        });
    }
}

fn find_library(state: &Mutex<SharedState>) -> Result<PathBuf, LoaderError> {
    if let Some(library) = neon_loader::local_library()? {
        return Ok(library);
    }

    state.lock().status_text = "Downloading...".to_owned();

    let library = neon_loader::download_library()?;

    state.lock().status_text = "Injecting...".to_owned();

    Ok(library)
}

fn close_button_rect(width: f32) -> Rect {
    let inset = (HEADER_HEIGHT - 24.0) * 0.5;

    Rect::from_min_size(pos2(width - inset - 24.0, inset), vec2(24.0, 24.0))
}

fn minimize_button_rect(width: f32) -> Rect {
    let inset = (HEADER_HEIGHT - 24.0) * 0.5;

    Rect::from_min_size(
        pos2(width - inset - 24.0 - 4.0 - 24.0, inset),
        vec2(24.0, 24.0),
    )
}

fn list_height(count: usize) -> f32 {
    let rows = count.clamp(1, MAX_VISIBLE_ROWS);

    LIST_PAD * 2.0 + rows as f32 * ROW_HEIGHT + (rows - 1) as f32 * ROW_GAP
}

fn list_area_rect(width: f32, count: usize) -> Rect {
    let top = HEADER_HEIGHT + 4.0;
    let h = list_height(count);

    Rect::from_min_size(pos2(PAD, top), vec2(width - PAD * 2.0, h))
}

fn row_rect(list_rect: Rect, index: usize) -> Rect {
    let y = list_rect.min.y + LIST_PAD + index as f32 * (ROW_HEIGHT + ROW_GAP);

    Rect::from_min_size(
        pos2(list_rect.min.x + LIST_PAD, y),
        vec2(list_rect.width() - LIST_PAD * 2.0, ROW_HEIGHT),
    )
}

fn action_button_rects(
    width: f32,
    height: f32,
    _show_unload: bool,
    unload_reveal: f32,
) -> (Rect, Rect, Rect) {
    let y = height - PAD - ACTION_HEIGHT;
    let full_w = width - PAD * 2.0;
    let unload_slot = (ICON_BTN_SIZE + BTN_GAP) * unload_reveal;

    let inject_w = (full_w - ICON_BTN_SIZE - BTN_GAP - unload_slot).max(60.0);

    let inject = Rect::from_min_size(pos2(PAD, y), vec2(inject_w, ACTION_HEIGHT));
    let refresh = Rect::from_min_size(
        pos2(inject.max.x + BTN_GAP, y),
        vec2(ICON_BTN_SIZE, ACTION_HEIGHT),
    );
    let unload = Rect::from_min_size(
        pos2(refresh.max.x + BTN_GAP, y),
        vec2(ICON_BTN_SIZE * unload_reveal, ACTION_HEIGHT),
    );

    (inject, refresh, unload)
}

fn hit(rect: Rect, x: f32, y: f32) -> bool {
    rect.width() > 0.0
        && rect.height() > 0.0
        && x >= rect.min.x
        && x <= rect.max.x
        && y >= rect.min.y
        && y <= rect.max.y
}

fn draw_rotated_icon(
    painter: &mut Painter<'_>,
    center: Pos2,
    icon: &str,
    size: f32,
    angle: f32,
    color: Color,
) {
    let shaped = painter.shape_text(icon, FontFace::Icons.weight());
    let Some(glyph) = shaped.glyphs.iter().find(|g| g.visible) else {
        return;
    };
    let [left, top, right, bottom] = glyph.bounds;

    let w = (right - left) * size;
    let h = (bottom - top) * size;

    let rect = [center.x - w * 0.5, center.y - h * 0.5, w, h];
    let mut primitive = Primitive::glyph(rect, color.packed(), glyph.band_offset);

    primitive.rotation = angle;
    painter.primitive(primitive);
}

fn draw_logo(painter: &mut Painter<'_>, x: f32, y: f32, size: f32, tint: Color) {
    let [tr, tg, tb, ta] = tint.to_array();

    let tint_rgba = |rgb: [u8; 3]| -> Color {
        let mul = |a: u8, b: u8| ((u16::from(a) * u16::from(b) + 127) / 255) as u8;

        Color::rgba(mul(rgb[0], tr), mul(rgb[1], tg), mul(rgb[2], tb), ta)
    };

    for layer in font::logo() {
        let mut primitive = Primitive::new(
            PrimitiveKind::Glyph,
            [x, y, size, size],
            tint_rgba(layer.top).packed(),
        );

        primitive.fill_end = tint_rgba(layer.bottom).packed();
        primitive.outline = layer.band_offset;
        primitive.gradient = 4;
        primitive.span = [layer.start, layer.end];
        primitive.extra = [0.0, 0.0, 1.0, 1.0];
        painter.push_raw(primitive);
    }
}

fn bool_f(value: bool) -> f32 {
    if value { 1.0 } else { 0.0 }
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn smooth(current: f32, target: f32, speed: f32, dt: f32) -> f32 {
    let factor = 1.0 - (-speed * dt).exp();

    current + (target - current) * factor
}

fn step_smooth(current: &mut f32, target: f32, speed: f32, dt: f32) -> bool {
    let next = smooth(*current, target, speed, dt);

    if (next - target).abs() < 0.002 {
        *current = target;

        false
    } else {
        *current = next;

        true
    }
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_array();
    let [br, bg, bb, ba] = b.to_array();
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;

    Color::rgba(mix(ar, br), mix(ag, bg), mix(ab, bb), mix(aa, ba))
}

fn scale_alpha(color: Color, factor: f32) -> Color {
    let [r, g, b, a] = color.to_array();
    let alpha = (f32::from(a) * factor.clamp(0.0, 1.0)).round() as u8;

    Color::rgba(r, g, b, alpha)
}

fn with_alpha(color: Color, alpha: u8) -> Color {
    let [r, g, b, _] = color.to_array();

    Color::rgba(r, g, b, alpha)
}

fn brighten(color: Color, factor: f32) -> Color {
    let [r, g, b, a] = color.to_array();
    let scale = |c: u8| (f32::from(c) * factor).round().clamp(0.0, 255.0) as u8;

    Color::rgba(scale(r), scale(g), scale(b), a)
}

fn darken(color: Color, factor: f32) -> Color {
    brighten(color, factor)
}

fn radii(radius: f32) -> Radii {
    Radii([radius; 4])
}

fn font_id(size: f32, face: FontFace) -> FontId {
    FontId {
        size,
        weight: face.weight(),
    }
}
