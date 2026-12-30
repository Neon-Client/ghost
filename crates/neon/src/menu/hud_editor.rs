use neon_ui::Color;

use crate::{
    config,
    hud::{HudElement, MAX_SCALE, MIN_SCALE, Placement, SCREEN_MARGIN},
    menu::{context::hovering, style},
    ui::{
        canvas::{Align, Canvas, Fill, Text},
        color::Rgba,
        font::FontFace,
        input::{Button, MouseEvent},
    },
};

const FRAME_PAD: f32 = 2.0;
const LINE_THICKNESS: f32 = 0.75;
const CORNERS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];

enum Drag {
    Move {
        element: HudElement,
        grab: [f32; 2],
    },
    Resize {
        element: HudElement,
        corner: [f32; 2],
        fixed: [f32; 2],
        start_scale: f32,
        start_extent: f32,
    },
}

pub struct HudEditor {
    drag: Option<Drag>,
    guides: [Option<f32>; 2],
    viewport: [f32; 2],
}

impl Drag {
    fn element(&self) -> HudElement {
        match self {
            Self::Move { element, .. } | Self::Resize { element, .. } => *element,
        }
    }
}

impl HudEditor {
    pub fn new() -> Self {
        Self {
            drag: None,
            guides: [None; 2],
            viewport: [960.0, 540.0],
        }
    }

    pub fn stop(&mut self) {
        if self.drag.take().is_some() {
            config::save();
        }

        self.guides = [None; 2];
    }

    pub fn on_mouse(&mut self, event: &MouseEvent) {
        if event.clicked(Button::Left) {
            self.start_drag(event.position());
        } else if event.clicked(Button::Right) {
            if let Some(element) = self.element_at(event.position()) {
                element.reset();
                config::save();
            }
        } else if event.released(Button::Left) {
            self.stop();
        }
    }

    pub fn render(
        &mut self,
        canvas: &mut Canvas,
        accent: Color,
        mouse: [f32; 2],
        viewport: [f32; 2],
    ) {
        self.viewport = viewport;
        self.update_drag(mouse);

        for (axis, guide) in self.guides.into_iter().enumerate() {
            let Some(position) = guide else {
                continue;
            };

            let line = if axis == 0 {
                Fill::rect(position, 0.0, LINE_THICKNESS, viewport[1])
            } else {
                Fill::rect(0.0, position, viewport[0], LINE_THICKNESS)
            };

            canvas.fill(line.color(accent.with_alpha(150)));
        }

        for element in HudElement::ALL {
            let rect = self.rect(element);
            let active = element.is_active();
            let dragged = self
                .drag
                .as_ref()
                .is_some_and(|drag| drag.element() == element);
            let hot = dragged || self.element_at(mouse) == Some(element);

            render_frame(canvas, element, rect, active, hot, accent, viewport);
        }

        canvas.text(
            Text::new(
                "Drag to move  \u{00b7}  Drag a corner to resize  \u{00b7}  Right-click to reset",
                viewport[0] * 0.5,
                viewport[1] - 50.0,
                6.75,
            )
            .face(FontFace::Medium)
            .align(Align::Center)
            .color(style::text_secondary(1.0)),
        );
    }

    fn rect(&self, element: HudElement) -> [f32; 4] {
        let size = element.size();
        let [x, y] = element.origin(self.viewport, size);

        [x, y, size[0], size[1]]
    }

    fn element_at(&self, point: [f32; 2]) -> Option<HudElement> {
        HudElement::ALL.into_iter().rev().find(|element| {
            let [x, y, width, height] = self.rect(*element);

            hovering(
                point[0],
                point[1],
                x - FRAME_PAD,
                y - FRAME_PAD,
                width + FRAME_PAD * 2.0,
                height + FRAME_PAD * 2.0,
            )
        })
    }

    fn start_drag(&mut self, point: [f32; 2]) {
        for element in HudElement::ALL.into_iter().rev() {
            let [x, y, width, height] = self.rect(element);

            for corner in CORNERS {
                let at = [x + corner[0] * width, y + corner[1] * height];

                if (point[0] - at[0]).hypot(point[1] - at[1]) <= 6.0 {
                    let fixed = [
                        x + (1.0 - corner[0]) * width,
                        y + (1.0 - corner[1]) * height,
                    ];

                    self.drag = Some(Drag::Resize {
                        element,
                        corner,
                        fixed,
                        start_scale: element.scale(),
                        start_extent: (at[0] - fixed[0]).hypot(at[1] - fixed[1]).max(1.0),
                    });

                    return;
                }
            }
        }

        if let Some(element) = self.element_at(point) {
            let [x, y, ..] = self.rect(element);

            self.drag = Some(Drag::Move {
                element,
                grab: [point[0] - x, point[1] - y],
            });
        }
    }

    fn update_drag(&mut self, mouse: [f32; 2]) {
        self.guides = [None; 2];

        let viewport = self.viewport;

        match self.drag.as_ref() {
            Some(&Drag::Move { element, grab }) => {
                let size = element.size();
                let (x, x_guide) = snap(mouse[0] - grab[0], size[0], viewport[0]);
                let (y, y_guide) = snap(mouse[1] - grab[1], size[1], viewport[1]);

                self.guides = [x_guide, y_guide];
                element.set_placement(Placement::anchored_at(
                    [x, y],
                    size,
                    viewport,
                    element.scale(),
                ));
            }

            Some(&Drag::Resize {
                element,
                corner,
                fixed,
                start_scale,
                start_extent,
            }) => {
                let extent = (mouse[0] - fixed[0]).hypot(mouse[1] - fixed[1]);
                let scale = (start_scale * extent / start_extent).clamp(MIN_SCALE, MAX_SCALE);
                let current = element.placement();

                element.set_placement(Placement { scale, ..current });

                let size = element.size();
                let origin = [
                    fixed[0] - (1.0 - corner[0]) * size[0],
                    fixed[1] - (1.0 - corner[1]) * size[1],
                ];

                element.set_placement(Placement::anchored_at(origin, size, viewport, scale));
            }

            None => {}
        }
    }
}

fn snap(origin: f32, size: f32, extent: f32) -> (f32, Option<f32>) {
    let targets = [
        (0.0, 0.0),
        (extent - size, extent),
        (SCREEN_MARGIN, SCREEN_MARGIN),
        (extent - SCREEN_MARGIN - size, extent - SCREEN_MARGIN),
        ((extent - size) * 0.5, extent * 0.5),
    ];

    targets
        .into_iter()
        .map(|(snapped, guide)| ((snapped - origin).abs(), snapped, guide))
        .filter(|(distance, ..)| *distance <= 4.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or((origin, None), |(_, snapped, guide)| (snapped, Some(guide)))
}

fn render_frame(
    canvas: &mut Canvas,
    element: HudElement,
    [x, y, width, height]: [f32; 4],
    active: bool,
    hot: bool,
    accent: Color,
    viewport: [f32; 2],
) {
    let color = if active {
        accent
    } else {
        style::text_muted(1.0)
    };
    let frame = [
        x - FRAME_PAD,
        y - FRAME_PAD,
        width + FRAME_PAD * 2.0,
        height + FRAME_PAD * 2.0,
    ];
    let fill_alpha = match (active, hot) {
        (true, true) => 44,
        (true, false) => 24,
        (false, true) => 26,
        (false, false) => 12,
    };

    let mut fill = Fill::rect(frame[0], frame[1], frame[2], frame[3])
        .radius(3.0)
        .color(color.with_alpha(fill_alpha));

    if active {
        fill = fill.outline(color.with_alpha(if hot { 255 } else { 205 }), 1.0);
    }

    canvas.fill(fill);

    if !active {
        dashed_outline(canvas, frame, color.with_alpha(if hot { 230 } else { 170 }));
    }

    for corner in CORNERS {
        const HANDLE_HALF: f32 = 2.5;

        canvas.fill(
            Fill::rect(
                frame[0] + corner[0] * frame[2] - HANDLE_HALF,
                frame[1] + corner[1] * frame[3] - HANDLE_HALF,
                HANDLE_HALF * 2.0,
                HANDLE_HALF * 2.0,
            )
            .radius(1.0)
            .color(style::text_primary(1.0))
            .outline(color, 0.75),
        );
    }

    const LABEL_SIZE: f32 = 6.5;
    const LABEL_HEIGHT: f32 = 12.0;

    let label = if active {
        element.label().to_owned()
    } else {
        format!("{} \u{00b7} Disabled", element.label())
    };
    let label_width = canvas.text_width(&label, FontFace::Medium, LABEL_SIZE) + 6.0;
    let label_x = frame[0].clamp(2.0, (viewport[0] - label_width - 2.0).max(2.0));
    let above = frame[1] - LABEL_HEIGHT - 3.0;
    let label_y = if above >= 2.0 {
        above
    } else {
        frame[1] + frame[3] + 3.0
    };

    canvas.fill(
        Fill::rect(label_x, label_y, label_width, LABEL_HEIGHT)
            .radius(style::PILL_RADIUS)
            .color(style::surface_elevated(1.0)),
    );
    canvas.text(
        Text::new(
            &label,
            label_x + label_width * 0.5,
            label_y + (LABEL_HEIGHT - LABEL_SIZE) * 0.5 + 0.75,
            LABEL_SIZE,
        )
        .face(FontFace::Medium)
        .align(Align::Center)
        .color(if active {
            style::text_primary(1.0)
        } else {
            style::text_muted(1.0)
        }),
    );
}

fn dashed_outline(canvas: &mut Canvas, [x, y, width, height]: [f32; 4], color: Color) {
    dashed_line(canvas, [x, y], width, true, color);
    dashed_line(canvas, [x, y + height - LINE_THICKNESS], width, true, color);
    dashed_line(canvas, [x, y], height, false, color);
    dashed_line(
        canvas,
        [x + width - LINE_THICKNESS, y],
        height,
        false,
        color,
    );
}

fn dashed_line(canvas: &mut Canvas, [x, y]: [f32; 2], length: f32, horizontal: bool, color: Color) {
    let mut at = 0.0;

    while at < length {
        const DASH_LENGTH: f32 = 4.0;

        let segment = DASH_LENGTH.min(length - at);
        let fill = if horizontal {
            Fill::rect(x + at, y, segment, LINE_THICKNESS)
        } else {
            Fill::rect(x, y + at, LINE_THICKNESS, segment)
        };

        canvas.fill(fill.color(color));
        at += DASH_LENGTH + 3.0;
    }
}
