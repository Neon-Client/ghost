use std::collections::HashMap;

use jni::Env;
use neon_sdk::{SdkError, effect_icon_area, gui_size};
use neon_ui::{Color, Ui};

use crate::{
    feature::{
        Category, Choice, ColorPicker, Feature, Listed, Metadata, MultiChoice, Number, Toggle,
        entries,
    },
    hud::{self, Edge, HudElement},
    options, settings,
    ui::{
        animation::{self, Animator, Ease},
        canvas::{Canvas, Fill, Merged, Text},
        color::{Rgba, rgb},
        font::FontFace,
        theme,
    },
};

options! {
    pub enum FontMode {
        GoogleSansFlexRegular = "Google Sans Flex Regular",
        GoogleSansFlexMedium = "Google Sans Flex Medium",
        GoogleSansFlexSemibold = "Google Sans Flex Bold",
        JetBrainsMono = "Jetbrains Mono",
    }
}

options! {
    pub enum HudComponent {
        EnabledList = "Enabled List",
    }
}

options! {
    pub enum ColorScheme {
        GlobalAccent = "Global Accent",
        Neon = "Neon",
        Rainbow = "Rainbow",
        Custom = "Custom",
    }
}

options! {
    pub enum GradientStyle {
        Flowing = "Flowing",
        Classic = "Classic",
    }
}

options! {
    pub enum EnabledListStyle {
        Rounded = "Rounded",
        Sharp = "Sharp",
        SharpOutline = "Sharp Outline",
    }
}

struct RowAnim {
    toggle: Animator,
}

struct InterfaceState {
    rows: HashMap<&'static str, RowAnim>,
    effect_icons: Option<[f32; 2]>,
}

struct VisibleRow {
    text: String,
    width: f32,
    anim: f32,
}

pub struct InterfaceFeature {
    pub font_type: Choice<FontMode>,
    pub components: MultiChoice<HudComponent>,
    pub scale: Number<f32>,
    pub color_scheme: Choice<ColorScheme>,
    pub gradient_style: Choice<GradientStyle>,
    pub rainbow_saturation: Number<f32>,
    pub rainbow_speed: Number<f64>,
    pub first_color: ColorPicker,
    pub second_color: ColorPicker,
    pub enabled_list_style: Choice<EnabledListStyle>,
    pub background_alpha: Number<i32>,
    pub lower_casing: Toggle,
    pub hide_visuals: Toggle,
    pub sync_background: Toggle,
    pub text_shadow: Toggle,
    pub show_suffix: Toggle,
    pub suffix_color: ColorPicker,
    state: InterfaceState,
}

impl FontMode {
    pub fn face(self) -> FontFace {
        match self {
            Self::GoogleSansFlexRegular => FontFace::Regular,
            Self::GoogleSansFlexMedium => FontFace::Medium,
            Self::GoogleSansFlexSemibold => FontFace::Semibold,
            Self::JetBrainsMono => FontFace::JetBrains,
        }
    }
}

impl InterfaceFeature {
    pub fn new() -> Self {
        Self {
            font_type: Choice::new("font_type", "Font", FontMode::GoogleSansFlexMedium),
            components: MultiChoice::new("components", "Components", &[HudComponent::EnabledList]),
            scale: Number::new("scale", "Scale", 0.5..=2.0, 1.0).step(0.05),
            color_scheme: Choice::new("color_scheme", "Color Scheme", ColorScheme::GlobalAccent),
            gradient_style: Choice::new("gradient_style", "Gradient Style", GradientStyle::Flowing),
            rainbow_saturation: Number::new(
                "rainbow_saturation",
                "Rainbow Saturation",
                0.1..=1.0,
                0.35,
            )
            .step(0.05),
            rainbow_speed: Number::new("rainbow_speed", "Rainbow Speed", 0.1..=5.0, 1.0).step(0.1),
            first_color: ColorPicker::new("first_color", "First Color", rgb(252, 73, 190)),
            second_color: ColorPicker::new("second_color", "Second Color", rgb(73, 151, 252)),
            enabled_list_style: Choice::new(
                "enabled_list_style",
                "Style",
                EnabledListStyle::Rounded,
            ),
            background_alpha: Number::new("background_alpha", "Background Alpha", 0..=255, 120),
            lower_casing: Toggle::new("lower_casing", "Lower Casing", true),
            hide_visuals: Toggle::new("hide_visuals", "Hide Visuals", true),
            sync_background: Toggle::new("sync_background", "Sync Background", false),
            text_shadow: Toggle::new("text_shadow", "Text Shadow", true),
            show_suffix: Toggle::new("show_suffix", "Suffix", true),
            suffix_color: ColorPicker::new("suffix_color", "Suffix Color", Color::WHITE),
            state: InterfaceState {
                rows: HashMap::new(),
                effect_icons: None,
            },
        }
    }
}

impl Feature for InterfaceFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "interface",
            name: "Interface",
            category: Category::Visual,
            description: "Shows the Neon interface",
        }
    }

    fn enabled_by_default(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        let scheme = self.color_scheme.get();
        let has_list = self.components.contains(HudComponent::EnabledList);

        settings![
            self.font_type,
            self.components,
            self.scale,
            self.color_scheme; "Colors",
            self.gradient_style => scheme != ColorScheme::Rainbow; "Colors",
            self.rainbow_saturation => scheme == ColorScheme::Rainbow; "Colors",
            self.rainbow_speed => scheme == ColorScheme::Rainbow; "Colors",
            self.first_color => scheme == ColorScheme::Custom; "Colors",
            self.second_color => scheme == ColorScheme::Custom; "Colors",
            self.enabled_list_style => has_list; "Enabled List",
            self.background_alpha => has_list; "Enabled List",
            self.lower_casing => has_list; "Enabled List",
            self.hide_visuals => has_list; "Enabled List",
            self.sync_background => has_list; "Enabled List",
            self.text_shadow => has_list; "Enabled List",
            self.show_suffix => has_list; "Enabled List",
            self.suffix_color => has_list && self.show_suffix.get(); "Enabled List",
        ]
    }

    fn on_frame(&mut self, env: &mut Env) -> Result<(), SdkError> {
        self.state.effect_icons = if self.components.contains(HudComponent::EnabledList) {
            effect_icon_fraction(env)?
        } else {
            None
        };

        Ok(())
    }

    fn on_hud_foreground(&mut self, ui: &mut Ui) {
        let screen = ui.screen_rect();
        let scale = crate::menu::gui_scale(screen.width(), screen.height());
        let face = self.font_type.get().face();
        let mut canvas = Canvas::new(ui.painter(), scale, theme::classic_gradient());

        if self.components.contains(HudComponent::EnabledList) {
            const LIST_PADDING: f32 = 3.0;
            const TEXT_SIZE: f32 = 9.0;

            let hide_visuals = self.hide_visuals.get();
            let lower_case = self.lower_casing.get();
            let show_suffix = self.show_suffix.get();
            let text_shadow = self.text_shadow.get();
            let suffix_hex = self.suffix_color.get().hex();
            let list_scale = self.scale.get() * HudElement::EnabledList.scale();
            let row_height = TEXT_SIZE + (LIST_PADDING - 1.0);
            let style = self.enabled_list_style.get();
            let outline = style == EnabledListStyle::SharpOutline;
            let rounded = style == EnabledListStyle::Rounded;
            let top_padding = if outline { 2.0 } else { 1.0 };
            let mut visible = Vec::new();

            for entry in entries().iter() {
                let metadata = entry.metadata();
                let name = metadata.name;
                let hidden = hide_visuals && metadata.category == Category::Visual;
                let active = entry.is_enabled() && !hidden;

                let row = self.state.rows.entry(name).or_insert_with(|| RowAnim {
                    toggle: Animator::new(200.0, Ease::CubicOut).with_value(if active {
                        1.0
                    } else {
                        0.0
                    }),
                });
                let anim = row.toggle.set(active).update().get();

                if anim <= 0.001 {
                    continue;
                }

                let mut label = if lower_case {
                    name.to_lowercase()
                } else {
                    name.to_owned()
                };

                if show_suffix
                    && let Some(suffix) = entry.try_suffix()
                    && !suffix.is_empty()
                {
                    let suffix = if lower_case {
                        suffix.to_lowercase()
                    } else {
                        suffix
                    };

                    label = format!("{label} \u{00a7}{suffix_hex}{suffix}");
                }

                let width = canvas.text_width(&label, face, TEXT_SIZE);

                visible.push(VisibleRow {
                    text: label,
                    width,
                    anim,
                });
            }

            if visible.is_empty() {
                return;
            }

            visible.sort_by(|a, b| b.width.total_cmp(&a.width));

            let placement = HudElement::EnabledList.placement();

            if placement.vertical == Edge::End {
                visible.reverse();
            }

            let align = placement.horizontal.fraction();
            let list_width = visible
                .iter()
                .map(|row| (row.width + LIST_PADDING * 2.0) * row.anim)
                .fold(0.0, f32::max);
            let list_height =
                top_padding + visible.iter().map(|row| row_height * row.anim).sum::<f32>();

            let size = [list_width * list_scale, list_height * list_scale];

            HudElement::EnabledList.report(size);

            let mut origin = placement.origin(canvas.size, size);

            if !hud::is_editing()
                && let Some(icons) = self.state.effect_icons
            {
                origin = clear_of_effect_icons(origin, size, canvas.size, icons);
            }

            let [left, top] = origin;
            let row_left = |width: f32| left + (list_width - width) * align;
            let bg_alpha = self.background_alpha.get();
            let sync_bg = self.sync_background.get();

            let rainbow = self.color_scheme.get() == ColorScheme::Rainbow;
            let rainbow_time = if rainbow {
                animation::wall_millis() as f64 * self.rainbow_speed.get()
            } else {
                0.0
            };

            let rainbow_sat = self.rainbow_saturation.get();
            let shadow_first = if rainbow {
                theme::rainbow(rainbow_time, 0, rainbow_sat)
            } else {
                theme::first()
            };

            let shadow_second = if rainbow {
                theme::rainbow(
                    rainbow_time,
                    ((visible.len().saturating_sub(1)) * 240) as i32,
                    rainbow_sat,
                )
            } else {
                theme::second()
            };

            let bg_color = if sync_bg {
                theme::first().with_alpha(bg_alpha)
            } else {
                Color::BLACK.with_alpha(bg_alpha)
            };

            let bg_grad = sync_bg.then(|| theme::second().with_alpha(bg_alpha));

            canvas.scaled_around(left, top, list_scale, |canvas| {
                let mut rects = Vec::with_capacity(visible.len());
                let mut cursor_y = top + top_padding;
                let mut remaining_top_inset = (LIST_PADDING - 2.0).max(0.0);

                for row in &visible {
                    let current_w = (row.width + LIST_PADDING * 2.0) * row.anim;
                    let first_offset = remaining_top_inset * row.anim;

                    remaining_top_inset *= 1.0 - row.anim;

                    let rect_h = row_height * row.anim + first_offset;

                    rects.push([
                        row_left(current_w),
                        cursor_y - first_offset,
                        current_w,
                        rect_h,
                    ]);
                    cursor_y += row_height * row.anim;
                }

                if rounded {
                    let shadow = theme::shadow_enabled().then(|| {
                        (
                            theme::shadow_radius(),
                            shadow_first.with_alpha(230),
                            shadow_second.with_alpha(230),
                        )
                    });

                    canvas.merged(Merged {
                        rects: &rects,
                        radius: 4.5,
                        smoothing: 2.0,
                        color: bg_color,
                        gradient: bg_grad,
                        shadow,
                        blur: theme::blur_enabled(),
                    });
                } else {
                    if theme::shadow_enabled() {
                        canvas.merged(Merged {
                            rects: &rects,
                            radius: 0.0,
                            smoothing: 0.0,
                            color: Color::TRANSPARENT,
                            gradient: None,
                            shadow: Some((theme::shadow_radius(), shadow_first, shadow_second)),
                            blur: false,
                        });
                    }

                    canvas.merged(Merged {
                        rects: &rects,
                        radius: 0.0,
                        smoothing: 2.0,
                        color: bg_color,
                        gradient: bg_grad,
                        shadow: None,
                        blur: theme::blur_enabled(),
                    });

                    if outline {
                        let mut cap_width = 0.0f32;

                        for row in visible.iter().rev() {
                            let full_w = row.width + LIST_PADDING * 2.0;

                            cap_width = full_w * row.anim + cap_width * (1.0 - row.anim);
                        }

                        let cap_color = outline_color(rainbow, rainbow_time, rainbow_sat, 0);

                        canvas.fill(
                            Fill::rect(row_left(cap_width), top, cap_width, 1.0)
                                .color(cap_color)
                                .gradient((!rainbow).then(theme::second)),
                        );

                        for (index, rect) in rects.iter().enumerate() {
                            let color = outline_color(rainbow, rainbow_time, rainbow_sat, index);
                            let grad = (!rainbow).then(theme::second);

                            canvas.fill(
                                Fill::rect(rect[0] + rect[2] - 1.0, rect[1], 1.0, rect[3])
                                    .color(color)
                                    .gradient(grad),
                            );
                            canvas.fill(
                                Fill::rect(rect[0], rect[1], 1.0, rect[3])
                                    .color(color)
                                    .gradient(grad),
                            );

                            if let Some(next) = rects.get(index + 1) {
                                let diff = (rect[0] - next[0]).abs();

                                if diff > 0.5 {
                                    canvas.fill(
                                        Fill::rect(
                                            rect[0].min(next[0]),
                                            rect[1] + rect[3],
                                            diff + 1.0,
                                            1.0,
                                        )
                                        .color(color)
                                        .gradient(grad),
                                    );
                                }
                            } else {
                                canvas.fill(
                                    Fill::rect(rect[0], rect[1] + rect[3], rect[2], 1.0)
                                        .color(color)
                                        .gradient(grad),
                                );
                            }
                        }
                    }
                }

                let mut offset = top + top_padding;

                for (index, row) in visible.iter().enumerate() {
                    let alpha = (255.0 * row.anim).round() as i32;

                    let (first, second) = if rainbow {
                        let col = theme::rainbow(rainbow_time, (index * 240) as i32, rainbow_sat)
                            .with_alpha(alpha);

                        (col, Some(col))
                    } else {
                        let first = theme::first().with_alpha(alpha);
                        let second = theme::second().with_alpha(alpha);

                        (first, (first != second).then_some(second))
                    };

                    let full_w = row.width + LIST_PADDING * 2.0;
                    let animated_w = full_w * row.anim;
                    let start_x = row_left(full_w) + LIST_PADDING;
                    let text_y = offset + (LIST_PADDING * 0.5 - 0.5);

                    canvas.scissor(
                        row_left(animated_w),
                        offset,
                        animated_w,
                        row_height * row.anim,
                        |canvas| {
                            canvas.text(
                                Text::new(&row.text, start_x, text_y, TEXT_SIZE)
                                    .face(face)
                                    .color(first)
                                    .gradient(second)
                                    .shadow_if(text_shadow),
                            );
                        },
                    );

                    offset += row_height * row.anim;
                }
            });
        }

        canvas.finish();
    }
}

fn outline_color(rainbow: bool, time: f64, saturation: f32, index: usize) -> Color {
    if rainbow {
        theme::rainbow(time, (index * 240) as i32, saturation)
    } else {
        theme::first()
    }
}

fn effect_icon_fraction(env: &mut Env) -> Result<Option<[f32; 2]>, SdkError> {
    let Some([width, height]) = effect_icon_area(env)? else {
        return Ok(None);
    };
    let [gui_width, gui_height] = gui_size(env)?;

    let fraction = [
        width as f32 / gui_width as f32,
        height as f32 / gui_height as f32,
    ];

    Ok((gui_width > 0 && gui_height > 0).then_some(fraction))
}

fn clear_of_effect_icons(
    [x, y]: [f32; 2],
    [width, _]: [f32; 2],
    [viewport_width, viewport_height]: [f32; 2],
    [icons_width, icons_height]: [f32; 2],
) -> [f32; 2] {
    const GAP: f32 = 2.0;

    let icons_left = viewport_width * (1.0 - icons_width);
    let icons_bottom = viewport_height * icons_height + GAP;

    if x + width > icons_left && y < icons_bottom {
        [x, icons_bottom]
    } else {
        [x, y]
    }
}
