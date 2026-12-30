use std::time::{Duration, Instant};

use jni::Env;
use neon_sdk::{AttackEntity, EntityType, Minecraft, SdkError, SkinImage};
use neon_ui::{Color, Image, Ui};

use crate::{
    feature::{
        Category, Feature, Listed, Metadata, Number, Unit, combat::AimAssistFeature, with_enabled,
    },
    hud::{self, HudElement},
    menu::{gui_scale, truncate_text},
    settings,
    ui::{
        animation::{self, Animator, Ease},
        canvas::{Align, Canvas, Fill, Text},
        color::{Rgba, rgb, rgba},
        font::FontFace,
        icons, theme,
    },
};

struct Snapshot {
    id: i32,
    name: String,
    health: f32,
    max_health: f32,
    armor: f32,
    is_player: bool,
    face: Option<Image>,
    face_checked: Option<Instant>,
}

struct State {
    last_attack: Option<(i32, Instant)>,
    active: Option<i32>,
    snapshot: Option<Snapshot>,
    visible: Animator,
    pop: Animator,
    shown_health: f32,
    shown_armor: f32,
}

pub struct TargetDisplayFeature {
    duration: Number<f64>,
    state: State,
}

impl TargetDisplayFeature {
    pub fn new() -> Self {
        Self {
            duration: Number::new("duration", "Duration", 1.0..=10.0, 3.0)
                .step(0.5)
                .unit(Unit::Seconds),
            state: State {
                last_attack: None,
                active: None,
                snapshot: None,
                visible: Animator::new(200.0, Ease::CubicOut),
                pop: Animator::new(280.0, Ease::BackOut),
                shown_health: -1.0,
                shown_armor: -1.0,
            },
        }
    }

    fn wanted_target(&self) -> Option<i32> {
        let window = Duration::from_secs_f64(self.duration.get());

        self.state
            .last_attack
            .filter(|(_, at)| at.elapsed() <= window)
            .map(|(id, _)| id)
            .or_else(|| with_enabled::<AimAssistFeature, _>(AimAssistFeature::target_id).flatten())
    }

    fn refresh(&mut self, env: &mut Env, id: i32) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;
        let entity = match minecraft.level(env)? {
            Some(level) => level.entity(env, id)?,
            None => None,
        };

        let Some(entity) = entity else {
            if let Some(snapshot) = self.state.snapshot.as_mut().filter(|shot| shot.id == id) {
                snapshot.health = 0.0;
            }

            return Ok(());
        };

        if !entity.is_living(env)? {
            return Ok(());
        }

        if self
            .state
            .snapshot
            .as_ref()
            .is_none_or(|shot| shot.id != id)
        {
            let is_player = entity.entity_type(env)? == EntityType::Player;

            self.state.snapshot = Some(Snapshot {
                id,
                name: entity.name(env)?,
                health: 0.0,
                max_health: 1.0,
                armor: 0.0,
                is_player,
                face: None,
                face_checked: None,
            });
            self.state.shown_health = -1.0;
            self.state.shown_armor = -1.0;
        }

        let health = if entity.is_alive(env)? {
            entity.health(env)?.max(0.0)
        } else {
            0.0
        };
        let max_health = entity.max_health(env)?.max(1.0);
        let armor = entity.armor(env)? as f32;

        if let Some(snapshot) = self.state.snapshot.as_mut()
            && snapshot.is_player
            && snapshot
                .face_checked
                .is_none_or(|checked| checked.elapsed() >= Duration::from_secs(1))
        {
            snapshot.face_checked = Some(Instant::now());

            if let Some(face) = entity.skin(env)?.as_ref().and_then(face_image) {
                snapshot.face = Some(face);
            }
        }

        if let Some(snapshot) = self.state.snapshot.as_mut() {
            snapshot.health = health;
            snapshot.max_health = max_health;
            snapshot.armor = armor;
        }

        Ok(())
    }
}

impl Feature for TargetDisplayFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "target_display",
            name: "Target Display",
            category: Category::Visual,
            description: "Shows the last attacked or aimed target",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.duration]
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.state.last_attack = None;
        self.state.active = None;
        self.state.snapshot = None;
        self.state.visible.value(0.0);

        Ok(())
    }

    fn on_frame(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let preview = if hud::is_editing() {
            match Minecraft::get(env)?.player(env)? {
                Some(player) => Some(player.id(env)?),
                None => None,
            }
        } else {
            None
        };

        self.state.active = preview.or_else(|| self.wanted_target());

        if let Some(id) = self.state.active {
            self.refresh(env, id)?;
        }

        Ok(())
    }

    fn on_post_attack(&mut self, env: &mut Env, event: &mut AttackEntity) -> Result<(), SdkError> {
        self.state.last_attack = Some((event.target.id(env)?, Instant::now()));

        Ok(())
    }

    fn on_hud(&mut self, ui: &mut Ui) {
        const POP_FROM: f32 = 0.75;

        let element = HudElement::TargetDisplay;
        let shown = self.state.active.is_some() && self.state.snapshot.is_some();
        let visible = self.state.visible.set(shown).update().get();
        let pop = POP_FROM + (1.0 - POP_FROM) * self.state.pop.set(shown).update().get();

        let Some(snapshot) = self.state.snapshot.as_ref().filter(|_| visible > 0.01) else {
            return;
        };

        const HEALTH_SMOOTHING_MS: f32 = 90.0;

        self.state.shown_health = animation::smooth(
            self.state.shown_health,
            snapshot.health,
            HEALTH_SMOOTHING_MS,
        );
        self.state.shown_armor =
            animation::smooth(self.state.shown_armor, snapshot.armor, HEALTH_SMOOTHING_MS);

        let screen = ui.screen_rect();
        let mut canvas = Canvas::new(
            ui.painter(),
            gui_scale(screen.width(), screen.height()),
            theme::classic_gradient(),
        );

        const NAME_SIZE: f32 = 9.25;
        const NAME_BADGE_GAP: f32 = 3.0;
        const HEALTH_SIZE: f32 = 6.0;

        let health_text = format!("{:.1}", snapshot.health);
        let health_width = canvas.text_width(&health_text, FontFace::Semibold, HEALTH_SIZE);
        let badge_width = health_width + 2.5 * 2.0;
        let name_width = canvas.text_width(&snapshot.name, FontFace::Semibold, NAME_SIZE);

        let body_width = (name_width + NAME_BADGE_GAP + badge_width).clamp(88.0, 200.0);

        const HEAD_SIZE: f32 = 30.0;
        const HEAD_PAD: f32 = 3.5;

        const PANEL_HEIGHT: f32 = HEAD_SIZE + HEAD_PAD * 2.0;
        const PANEL_PADDING: f32 = 3.5;

        let scale = element.scale();
        let content_left = HEAD_PAD + HEAD_SIZE + 3.0;
        let panel_width = content_left + body_width + PANEL_PADDING;

        let size = [panel_width * scale, PANEL_HEIGHT * scale];

        element.report(size);

        let [left, top] = element.origin(canvas.size, size);

        let health_ratio = (self.state.shown_health / snapshot.max_health).clamp(0.0, 1.0);
        let armor_ratio = (self.state.shown_armor / 20.0).clamp(0.0, 1.0);
        let blur = theme::blur_enabled();
        let shadow = theme::shadow_radius();
        let background = rgba(19, 21, 28, if blur { 170 } else { 242 });
        let badge = rgba(34, 38, 50, if blur { 205 } else { 235 });
        let track = rgba(66, 73, 92, 235);
        let blur_alpha = if blur { 1.0 } else { 0.0 };

        canvas.faded(visible, |canvas| {
            canvas.scaled_around(left + size[0] * 0.5, top + size[1] * 0.5, pop, |canvas| {
                canvas.scaled_around(left, top, scale, |canvas| {
                    let panel = |fill: Fill| fill.color(background).blur_alpha(blur_alpha);

                    canvas.fill(
                        panel(Fill::rect(left, top, panel_width, PANEL_HEIGHT))
                            .radius(7.0)
                            .shadow(shadow, rgba(0, 0, 0, 140)),
                    );

                    const HEAD_RADIUS: f32 = 5.0;

                    if let Some(face) = &snapshot.face {
                        canvas.fill(
                            Fill::rect(left + HEAD_PAD, top + HEAD_PAD, HEAD_SIZE, HEAD_SIZE)
                                .radius(HEAD_RADIUS)
                                .persistent_shadow(5.0, rgba(0, 0, 0, 110)),
                        );
                        canvas.rounded_image(
                            face,
                            left + HEAD_PAD,
                            top + HEAD_PAD,
                            HEAD_SIZE,
                            HEAD_SIZE,
                            HEAD_RADIUS,
                        );
                    } else {
                        canvas.fill(
                            Fill::rect(left + HEAD_PAD, top + HEAD_PAD, HEAD_SIZE, HEAD_SIZE)
                                .radius(HEAD_RADIUS)
                                .color(badge),
                        );
                        canvas.text(
                            Text::icon(
                                icons::GHOST,
                                left + HEAD_PAD + HEAD_SIZE * 0.5,
                                top + HEAD_PAD + HEAD_SIZE * 0.5 - 4.5,
                                9.0,
                            )
                            .align(Align::Center)
                            .color(rgba(200, 207, 222, 255)),
                        );
                    }

                    let content_x = left + content_left;
                    let name = truncate_text(
                        canvas,
                        &snapshot.name,
                        FontFace::Semibold,
                        NAME_SIZE,
                        body_width - badge_width - NAME_BADGE_GAP,
                    );

                    canvas.text(
                        Text::new(&name, content_x, top + 3.625, NAME_SIZE)
                            .face(FontFace::Semibold)
                            .color(rgba(248, 250, 255, 255)),
                    );

                    let badge_x = content_x + body_width - badge_width;
                    let badge_y = top + PANEL_PADDING;

                    const BADGE_HEIGHT: f32 = 8.5;

                    canvas.fill(
                        Fill::rect(badge_x, badge_y, badge_width, BADGE_HEIGHT)
                            .radius(2.5)
                            .color(badge),
                    );
                    canvas.text(
                        Text::new(
                            &health_text,
                            badge_x + badge_width * 0.5,
                            badge_y + (BADGE_HEIGHT - HEALTH_SIZE) * 0.5 + 0.75,
                            HEALTH_SIZE,
                        )
                        .face(FontFace::Semibold)
                        .align(Align::Center)
                        .color(rgba(248, 250, 255, 255)),
                    );

                    const BAR_HEIGHT: f32 = 4.5;

                    let bars_bottom = HEAD_PAD + HEAD_SIZE;
                    let armor_y = bars_bottom - BAR_HEIGHT;
                    let health_y = armor_y - 2.0 - BAR_HEIGHT;

                    draw_bar(
                        canvas,
                        [content_x, top + health_y],
                        [body_width, BAR_HEIGHT],
                        track,
                        health_ratio,
                        health_color(health_ratio),
                    );

                    draw_bar(
                        canvas,
                        [content_x, top + armor_y],
                        [body_width, BAR_HEIGHT],
                        track,
                        armor_ratio,
                        rgb(110, 165, 255),
                    );
                });
            });
        });

        canvas.finish();
    }
}

pub(super) fn draw_bar(
    canvas: &mut Canvas,
    [x, y]: [f32; 2],
    [width, height]: [f32; 2],
    track: Color,
    ratio: f32,
    color: Color,
) {
    canvas.fill(
        Fill::rect(x, y, width, height)
            .radius(height * 0.5)
            .color(track),
    );

    if ratio > 0.0 {
        canvas.fill(
            Fill::rect(x, y, (width * ratio).max(height), height)
                .radius(height * 0.5)
                .color(color),
        );
    }
}

fn health_color(ratio: f32) -> Color {
    let low = rgb(242, 92, 92);
    let middle = rgb(250, 200, 80);
    let high = rgb(80, 220, 130);

    if ratio < 0.5 {
        low.mix(middle, ratio * 2.0)
    } else {
        middle.mix(high, (ratio - 0.5) * 2.0)
    }
}

fn face_image(skin: &SkinImage) -> Option<Image> {
    let unit = skin.width / 64;
    let size = unit * 8;

    if unit == 0 || skin.height < 16 * unit {
        return None;
    }

    let texel = |[u, v]: [u32; 2], x: u32, y: u32| {
        skin.pixels[((v * unit + y) * skin.width + u * unit + x) as usize]
    };
    let mut pixels = Vec::with_capacity((size * size) as usize);

    for y in 0..size {
        for x in 0..size {
            pixels.push(over(texel([8, 8], x, y), texel([40, 8], x, y)));
        }
    }

    Image::from_argb(size, size, &pixels)
}

fn over(base: u32, top: u32) -> u32 {
    let alpha = (top >> 24) as f32 / 255.0;
    let channel = |shift: u32| {
        let below = ((base >> shift) & 0xff) as f32;
        let above = ((top >> shift) & 0xff) as f32;

        ((below + (above - below) * alpha).round() as u32) << shift
    };

    0xff00_0000 | channel(16) | channel(8) | channel(0)
}
