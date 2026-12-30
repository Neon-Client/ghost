use neon_ui::{Color, Image};

use crate::{
    feature::Select,
    menu::{
        context::{GuiContext, POPUP_LAYER, PopupId, Row, hovering, truncate_text},
        style,
    },
    ui::{
        animation::{self, Animator, Ease},
        canvas::{Canvas, Fill, Text},
        color::{Rgba, rgba},
        font::FontFace,
        icons,
        input::{Button, KeyEvent, MouseEvent, MouseState},
        text_box::TextBox,
        theme,
    },
};

const BUTTON_HEIGHT: f32 = 13.5;
const BUTTON_Y_OFFSET: f32 = 10.5;
const ITEM_HEIGHT: f32 = 13.5;
const DROPDOWN_PADDING: f32 = 3.0;
const SEARCH_HEIGHT: f32 = 15.0;

pub trait Choices {
    fn labels(&self) -> Vec<&str>;

    fn is_selected(&self, index: usize) -> bool;

    fn select(&self, index: usize);

    fn display(&self) -> String;

    fn icon(&self, _index: usize) -> Option<&Image> {
        None
    }
}

impl Choices for &dyn Select {
    fn labels(&self) -> Vec<&str> {
        Select::labels(*self)
    }

    fn is_selected(&self, index: usize) -> bool {
        Select::is_selected(*self, index)
    }

    fn select(&self, index: usize) {
        Select::select(*self, index);
    }

    fn display(&self) -> String {
        Select::display(*self)
    }
}

struct Search {
    text_box: TextBox,
    last_blink: u64,
    show_caret: bool,
}

pub struct Dropdown {
    open: Animator,
    hover: Animator,
    hover_alpha: Animator,
    scrollbar_hover: Animator,
    switch: Animator,
    selection_anims: Vec<Animator>,
    selection_init: Vec<bool>,
    bar_hovered: bool,
    expanded: bool,
    current_hover_y: f32,
    current_selected_y: f32,
    x: f32,
    y: f32,
    width: f32,
    last_hovered: isize,
    hovered_since: u64,
    render_alpha: f32,
    mouse: [f32; 2],
    scroll_y: f32,
    target_scroll_y: f32,
    dragging_scrollbar: bool,
    scrollbar_offset: f32,
    previous_text: String,
    last_observed: Option<String>,
    close_on_select: bool,
    search: Option<Search>,
}

impl Dropdown {
    pub fn new(close_on_select: bool) -> Self {
        Self {
            open: Animator::new(260.0, Ease::CubicOut),
            hover: Animator::new(120.0, Ease::QuadOut),
            hover_alpha: Animator::new(140.0, Ease::QuadOut),
            scrollbar_hover: Animator::new(140.0, Ease::QuadOut),
            switch: Animator::new(110.0, Ease::QuadOut).with_value(1.0),
            selection_anims: Vec::new(),
            selection_init: Vec::new(),
            bar_hovered: false,
            expanded: false,
            current_hover_y: -1.0,
            current_selected_y: -1.0,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            last_hovered: -1,
            hovered_since: 0,
            render_alpha: 1.0,
            mouse: [0.0; 2],
            scroll_y: 0.0,
            target_scroll_y: 0.0,
            dragging_scrollbar: false,
            scrollbar_offset: 0.0,
            previous_text: String::new(),
            last_observed: None,
            close_on_select,
            search: None,
        }
    }

    pub fn searchable() -> Self {
        Self {
            search: Some(Search {
                text_box: TextBox::default(),
                last_blink: 0,
                show_caret: false,
            }),
            ..Self::new(false)
        }
    }

    pub fn query(&self) -> String {
        self.search
            .as_ref()
            .map(|search| search.text_box.value().trim().to_lowercase())
            .unwrap_or_default()
    }

    pub fn is_searching(&self) -> bool {
        self.expanded
            && self
                .search
                .as_ref()
                .is_some_and(|search| search.text_box.focused())
    }

    pub fn on_key(&mut self, event: &KeyEvent) -> bool {
        if !self.expanded {
            return false;
        }

        let Some(search) = &mut self.search else {
            return false;
        };

        let before = search.text_box.value();

        match event {
            KeyEvent::Key { key, modifiers } => {
                search.text_box.key_pressed(*key, *modifiers);
            }

            KeyEvent::Char(character) => {
                search.text_box.char_typed(*character);
            }

            KeyEvent::Paste(text) => {
                search.text_box.paste(text);
            }
        }

        if search.text_box.value() != before {
            self.reset_list();
        }

        true
    }

    pub fn height(&self) -> f32 {
        26.0
    }

    pub fn is_popup_active(&self) -> bool {
        self.expanded || self.open.get() > 0.001
    }

    pub fn close(&mut self) {
        self.expanded = false;
        self.dragging_scrollbar = false;
        self.last_hovered = -1;

        if let Some(search) = &mut self.search {
            search.text_box.set_focused(false);
        }
    }

    fn reset_list(&mut self) {
        self.scroll_y = 0.0;
        self.target_scroll_y = 0.0;
        self.current_hover_y = -1.0;
        self.current_selected_y = -1.0;
        self.selection_init.fill(false);
    }

    fn header(&self) -> f32 {
        if self.search.is_some() {
            SEARCH_HEIGHT
        } else {
            0.0
        }
    }

    pub fn render(
        &mut self,
        canvas: &mut Canvas,
        ctx: &mut GuiContext,
        id: PopupId,
        row: Row,
        title: &str,
        select: &dyn Choices,
    ) -> f32 {
        let Row {
            mouse,
            alpha,
            x,
            y,
            width,
            label_reserve,
        } = row;
        let labels = select.labels();
        let current_text = select.display();

        self.x = x;
        self.y = y;
        self.width = width;
        self.render_alpha = alpha.clamp(0.0, 1.0);
        self.mouse = mouse;
        self.ensure_animations(labels.len());

        if ctx.active_popup != Some(id) && self.expanded {
            self.close();
        }

        if let Some(last) = &self.last_observed
            && last != &current_text
        {
            self.previous_text = last.clone();
            self.switch.value(0.0);
            self.switch.target(1.0);
        }

        self.last_observed = Some(current_text.clone());

        let button_x = x;
        let button_y = y + BUTTON_Y_OFFSET;
        let button_width = width.max(20.0);

        self.bar_hovered = !ctx.is_popup_blocking(mouse[0], mouse[1])
            && hovering(
                mouse[0],
                mouse[1],
                button_x,
                button_y,
                button_width,
                BUTTON_HEIGHT,
            );

        let hover = self.hover.set(self.bar_hovered).update().get();
        let open = self.open.set(self.expanded).update().get();

        let button_color = style::input_bg(self.render_alpha)
            .mix(style::surface_hover(self.render_alpha), hover * 0.7)
            .mix(style::surface_elevated(self.render_alpha), open * 0.5);

        let title_max_w = (width - label_reserve).max(0.0);
        let title_text = truncate_text(canvas, title, FontFace::Medium, 7.0, title_max_w);
        let title_w = canvas.text_width(&title_text, FontFace::Medium, 7.0);

        canvas.text(
            Text::new(&title_text, x, y + 1.5, 7.0)
                .face(FontFace::Medium)
                .color(style::text_secondary(self.render_alpha)),
        );

        let mut button_fill = Fill::rect(button_x, button_y, button_width, BUTTON_HEIGHT)
            .radius(style::CONTROL_RADIUS)
            .color(button_color);

        if open > 0.01 {
            button_fill = button_fill.outline(
                ctx.accent
                    .with_alpha(style::scale_alpha(140.0 * open, self.render_alpha)),
                0.75,
            );
        }

        canvas.fill(button_fill);

        let switch_progress = self.switch.update().get();
        let max_text_width = (button_width - 20.0).max(0.0);
        let text_to_render = truncate_text(
            canvas,
            &current_text,
            FontFace::Medium,
            6.75,
            max_text_width,
        );

        canvas.scissor(
            button_x + 5.0,
            button_y,
            max_text_width,
            BUTTON_HEIGHT,
            |canvas| {
                if switch_progress < 0.999
                    && !self.previous_text.is_empty()
                    && self.previous_text != current_text
                {
                    let prev_y = switch_progress * -6.0;
                    let prev_alpha = (1.0 - switch_progress) * self.render_alpha;
                    let prev_text = truncate_text(
                        canvas,
                        &self.previous_text,
                        FontFace::Medium,
                        6.75,
                        max_text_width,
                    );

                    canvas.text(
                        Text::new(&prev_text, button_x + 5.0, button_y + 4.0 + prev_y, 6.75)
                            .face(FontFace::Medium)
                            .color(style::text_primary(prev_alpha)),
                    );

                    let next_y = (1.0 - switch_progress) * 6.0;

                    canvas.text(
                        Text::new(
                            &text_to_render,
                            button_x + 5.0,
                            button_y + 4.0 + next_y,
                            6.75,
                        )
                        .face(FontFace::Medium)
                        .color(style::text_primary(switch_progress * self.render_alpha)),
                    );
                } else {
                    canvas.text(
                        Text::new(&text_to_render, button_x + 5.0, button_y + 4.0, 6.75)
                            .face(FontFace::Medium)
                            .color(style::text_primary(self.render_alpha)),
                    );
                }
            },
        );

        let chevron_x = button_x + button_width - 8.0;
        let chevron_y = button_y + BUTTON_HEIGHT * 0.5 + 0.5;
        let chevron_color = style::text_muted(self.render_alpha).mix(
            ctx.accent
                .with_alpha(style::scale_alpha(255.0, self.render_alpha)),
            open.max(hover * 0.5),
        );

        canvas.text(
            Text::icon(icons::CHEVRON_DOWN, chevron_x - 3.25, button_y + 3.5, 6.5)
                .color(chevron_color)
                .rotate((180.0 * open).to_radians(), chevron_x, chevron_y),
        );

        if ctx.active_popup == Some(id) {
            if self.is_popup_active() {
                if let Some(search) = &mut self.search {
                    search.text_box.set_focused(self.expanded);
                }

                let bounds = self.popup_bounds(ctx.viewport, labels.len());

                if self.expanded {
                    ctx.popup_bounds = Some(bounds);
                }

                self.render_popup(canvas, ctx, &labels, select);
            } else {
                ctx.close_popup();
            }
        }

        title_w
    }

    pub fn on_mouse(&mut self, event: &MouseEvent, ctx: &mut GuiContext, id: PopupId) -> bool {
        if !event.clicked(Button::Left) || !self.bar_hovered {
            return false;
        }

        if self.expanded {
            self.close();
            ctx.popup_bounds = None;
        } else {
            self.expanded = true;
            ctx.set_active_popup(id);

            if let Some(search) = &mut self.search {
                search.text_box.set_focused(true);
            }
        }

        true
    }

    pub fn on_popup_mouse(
        &mut self,
        event: &MouseEvent,
        ctx: &mut GuiContext,
        select: &dyn Choices,
    ) -> bool {
        if !self.expanded {
            return false;
        }

        let labels = select.labels();
        let bounds = self.popup_bounds(ctx.viewport, labels.len());

        if event.state == MouseState::Released {
            let was_dragging = self.dragging_scrollbar;

            self.dragging_scrollbar = false;

            return was_dragging;
        }

        if event.state == MouseState::Scroll {
            if hovering(event.x, event.y, bounds[0], bounds[1], bounds[2], bounds[3]) {
                self.target_scroll_y -= event.scroll * 18.0;
            }

            return true;
        }

        if !event.clicked(Button::Left) {
            self.close();
            ctx.popup_bounds = None;

            return true;
        }

        if hovering(event.x, event.y, bounds[0], bounds[1], bounds[2], bounds[3]) {
            let max_scroll = self.max_scroll(ctx.viewport, labels.len());

            if event.y < bounds[1] + self.header() {
                return true;
            }

            if max_scroll > 0.0 && event.x >= bounds[0] + bounds[2] - 8.0 {
                self.dragging_scrollbar = true;
                self.scrollbar_offset = 0.0;
                self.set_scroll_from_cursor(event.y, bounds, max_scroll);

                return true;
            }

            if let Some(index) = self.hovered_index(event.x, event.y, bounds, labels.len()) {
                select.select(index);

                if self.close_on_select {
                    self.close();
                    ctx.popup_bounds = None;
                }
            }

            return true;
        }

        if hovering(
            event.x,
            event.y,
            self.x,
            self.y + BUTTON_Y_OFFSET,
            self.width.max(20.0),
            BUTTON_HEIGHT,
        ) {
            self.close();
            ctx.popup_bounds = None;

            return true;
        }

        self.close();
        ctx.popup_bounds = None;

        false
    }

    fn render_popup(
        &mut self,
        canvas: &mut Canvas,
        ctx: &GuiContext,
        labels: &[&str],
        select: &dyn Choices,
    ) {
        let open = self.open.set(self.expanded).update().get();

        if open <= 0.001 || (labels.is_empty() && self.search.is_none()) {
            return;
        }

        let bounds = self.popup_bounds(ctx.viewport, labels.len());
        let [dropdown_x, dropdown_y, dropdown_width, dropdown_height] = bounds;
        let max_scroll = self.max_scroll(ctx.viewport, labels.len());

        if self.dragging_scrollbar {
            self.set_scroll_from_cursor(self.mouse[1], bounds, max_scroll);
        }

        self.target_scroll_y = self.target_scroll_y.clamp(0.0, max_scroll);
        self.scroll_y +=
            (self.target_scroll_y - self.scroll_y) * (0.03 * animation::delta()).clamp(0.0, 1.0);
        self.scroll_y = self.scroll_y.clamp(0.0, max_scroll);

        if (self.target_scroll_y - self.scroll_y).abs() < 0.05 {
            self.scroll_y = self.target_scroll_y;
        }

        let popup_opacity = open * self.render_alpha;
        let scale = 0.96 + 0.04 * open;
        let pivot_x = dropdown_x + dropdown_width * 0.5;
        let pivot_y = dropdown_y + dropdown_height * 0.5;

        canvas.on_layer(POPUP_LAYER, |canvas| {
            canvas.scaled_around(pivot_x, pivot_y, scale, |canvas| {
                canvas.fill(
                    Fill::rect(dropdown_x, dropdown_y, dropdown_width, dropdown_height)
                        .radius(style::CARD_RADIUS)
                        .color(style::popup_bg(popup_opacity))
                        .blur_alpha(if theme::blur_enabled() {
                            popup_opacity
                        } else {
                            0.0
                        })
                        .shadow(8.0, rgba(0, 0, 0, style::scale_alpha(180.0, popup_opacity))),
                );

                self.render_search(canvas, ctx, bounds, popup_opacity);

                let header = self.header();

                canvas.scissor(
                    dropdown_x + 2.0,
                    dropdown_y + header + DROPDOWN_PADDING,
                    dropdown_width - 4.0,
                    dropdown_height - header - DROPDOWN_PADDING * 2.0,
                    |canvas| {
                        if labels.is_empty() {
                            canvas.text(
                                Text::new(
                                    "No items found",
                                    dropdown_x + 7.5,
                                    dropdown_y + header + DROPDOWN_PADDING + 4.25,
                                    7.25,
                                )
                                .face(FontFace::Medium)
                                .color(style::text_muted(popup_opacity)),
                            );

                            return;
                        }

                        let hovered =
                            self.hovered_index(self.mouse[0], self.mouse[1], bounds, labels.len());
                        let hovered_i = hovered.map_or(-1, |index| index as isize);

                        if hovered_i != self.last_hovered {
                            self.last_hovered = hovered_i;
                            self.hovered_since = animation::millis();
                        }

                        if let Some(index) = hovered {
                            let target = index as f32 * ITEM_HEIGHT;

                            self.current_hover_y = smooth_pos(self.current_hover_y, target, 15.0);
                        }

                        let hover_alpha = self
                            .hover_alpha
                            .set(hovered.is_some() && self.expanded)
                            .update()
                            .get()
                            * popup_opacity;

                        if hover_alpha > 0.001 && self.current_hover_y >= 0.0 {
                            canvas.fill(
                                Fill::rect(
                                    dropdown_x + 3.0,
                                    dropdown_y + header + DROPDOWN_PADDING + self.current_hover_y
                                        - self.scroll_y,
                                    dropdown_width - 6.0,
                                    ITEM_HEIGHT,
                                )
                                .radius(style::PILL_RADIUS)
                                .color(
                                    Color::WHITE.with_alpha(style::scale_alpha(18.0, hover_alpha)),
                                ),
                            );
                        }

                        let mut selected_count = 0usize;
                        let mut single_index = 0usize;

                        for index in 0..labels.len() {
                            let selected = select.is_selected(index);

                            if selected {
                                selected_count += 1;
                                single_index = index;
                            }

                            if !self.selection_init[index] {
                                self.selection_anims[index].value(if selected { 1.0 } else { 0.0 });
                                self.selection_init[index] = true;
                            }

                            self.selection_anims[index].set(selected).update();
                        }

                        if selected_count == 1 {
                            let target = single_index as f32 * ITEM_HEIGHT;

                            self.current_selected_y =
                                smooth_pos(self.current_selected_y, target, 30.0);

                            canvas.fill(
                                Fill::rect(
                                    dropdown_x + 3.0,
                                    dropdown_y
                                        + header
                                        + DROPDOWN_PADDING
                                        + self.current_selected_y
                                        - self.scroll_y,
                                    dropdown_width - 6.0,
                                    ITEM_HEIGHT,
                                )
                                .radius(style::PILL_RADIUS)
                                .color(
                                    ctx.accent
                                        .with_alpha(style::scale_alpha(30.0, popup_opacity)),
                                ),
                            );
                        } else if selected_count > 1 {
                            for index in 0..labels.len() {
                                let weight = self.selection_anims[index].get();

                                if weight <= 0.001 {
                                    continue;
                                }

                                let prev_selected = index > 0 && select.is_selected(index - 1);
                                let next_selected =
                                    index + 1 < labels.len() && select.is_selected(index + 1);
                                let top_r = if prev_selected {
                                    0.0
                                } else {
                                    style::PILL_RADIUS
                                };
                                let bottom_r = if next_selected {
                                    0.0
                                } else {
                                    style::PILL_RADIUS
                                };

                                canvas.fill(
                                    Fill::rect(
                                        dropdown_x + 3.0,
                                        dropdown_y
                                            + header
                                            + DROPDOWN_PADDING
                                            + index as f32 * ITEM_HEIGHT
                                            - self.scroll_y,
                                        dropdown_width - 6.0,
                                        ITEM_HEIGHT,
                                    )
                                    .radii(top_r, top_r, bottom_r, bottom_r)
                                    .color(
                                        ctx.accent.with_alpha(style::scale_alpha(
                                            30.0 * weight,
                                            popup_opacity,
                                        )),
                                    ),
                                );
                            }
                        }

                        let first = (self.scroll_y / ITEM_HEIGHT).floor().max(0.0) as usize;
                        let last = (first + (dropdown_height / ITEM_HEIGHT).ceil() as usize + 1)
                            .min(labels.len());
                        let mut item_y =
                            dropdown_y + header + DROPDOWN_PADDING + first as f32 * ITEM_HEIGHT
                                - self.scroll_y;

                        for index in first..last {
                            let weight = self.selection_anims[index].get();
                            let is_hovered = hovered == Some(index);
                            let unselected = style::text_secondary(popup_opacity).mix(
                                style::text_primary(popup_opacity),
                                if is_hovered { 1.0 } else { 0.0 },
                            );
                            let selected = ctx
                                .accent
                                .with_alpha(style::scale_alpha(255.0, popup_opacity))
                                .mix(
                                    Color::WHITE
                                        .with_alpha(style::scale_alpha(255.0, popup_opacity)),
                                    if is_hovered { 0.2 } else { 0.0 },
                                );

                            let text_color = unselected.mix(selected, weight);
                            let icon = select.icon(index);
                            let text_x = dropdown_x + if icon.is_some() { 19.0 } else { 7.5 };
                            let text_width = (dropdown_x + dropdown_width - 18.5 - text_x).max(0.0);
                            let label = labels[index];
                            let name_width = canvas.text_width(label, FontFace::Medium, 7.25);

                            let scroll_text = is_hovered && name_width > text_width;
                            let offset = if scroll_text {
                                marquee_offset(name_width - text_width, self.hovered_since)
                            } else {
                                0.0
                            };
                            let visible = if scroll_text {
                                label.to_owned()
                            } else {
                                truncate_text(canvas, label, FontFace::Medium, 7.25, text_width)
                            };

                            if let Some(image) = icon {
                                let height = 9.0;
                                let width = height * image.width() as f32 / image.height() as f32;

                                canvas.faded(popup_opacity, |canvas| {
                                    canvas.image(
                                        image,
                                        dropdown_x + 7.5 + (9.0 - width) * 0.5,
                                        item_y + (ITEM_HEIGHT - height) * 0.5,
                                        width,
                                        height,
                                    );
                                });
                            }

                            canvas.scissor(text_x, item_y, text_width, ITEM_HEIGHT, |canvas| {
                                canvas.text(
                                    Text::new(&visible, text_x - offset, item_y + 4.25, 7.25)
                                        .face(FontFace::Medium)
                                        .color(text_color),
                                );
                            });

                            if weight > 0.001 {
                                canvas.text(
                                    Text::icon(
                                        icons::CHECK,
                                        dropdown_x + dropdown_width - 14.0 + (1.0 - weight),
                                        item_y + 4.0 + (1.0 - weight),
                                        6.5 * (0.7 + 0.3 * weight),
                                    )
                                    .color(
                                        ctx.accent.with_alpha(style::scale_alpha(
                                            255.0 * weight,
                                            popup_opacity,
                                        )),
                                    ),
                                );
                            }

                            item_y += ITEM_HEIGHT;
                        }
                    },
                );

                if max_scroll > 0.0 {
                    let track_height = dropdown_height - header - DROPDOWN_PADDING * 2.0;
                    let thumb_height = ((track_height / (labels.len() as f32 * ITEM_HEIGHT))
                        * track_height)
                        .max(12.0);

                    let thumb_y = dropdown_y
                        + header
                        + DROPDOWN_PADDING
                        + (self.scroll_y / max_scroll) * (track_height - thumb_height);
                    let bar_hovered = hovering(
                        self.mouse[0],
                        self.mouse[1],
                        dropdown_x + dropdown_width - 9.0,
                        dropdown_y + header + DROPDOWN_PADDING,
                        9.0,
                        track_height,
                    );
                    let bar_hover = self
                        .scrollbar_hover
                        .set(bar_hovered || self.dragging_scrollbar)
                        .update()
                        .get();
                    let bar_color = rgba(120, 126, 142, style::scale_alpha(150.0, popup_opacity))
                        .mix(
                            ctx.accent
                                .with_alpha(style::scale_alpha(220.0, popup_opacity)),
                            bar_hover,
                        );

                    canvas.fill(
                        Fill::rect(
                            dropdown_x + dropdown_width - 4.0 - bar_hover * 0.5,
                            thumb_y,
                            2.0 + bar_hover,
                            thumb_height,
                        )
                        .radius(1.0)
                        .color(bar_color),
                    );
                }
            });
        });
    }

    fn render_search(
        &mut self,
        canvas: &mut Canvas,
        ctx: &GuiContext,
        bounds: [f32; 4],
        alpha: f32,
    ) {
        let [x, y, width, _] = bounds;
        let mouse = self.mouse;
        let Some(search) = &mut self.search else {
            return;
        };

        search.text_box.update(mouse, x, y, width, SEARCH_HEIGHT);

        canvas.text(
            Text::icon(icons::SEARCH, x + 6.5, y + 4.5, 6.5)
                .color(ctx.accent.with_alpha(style::scale_alpha(255.0, alpha))),
        );

        let text_x = x + 18.0;
        let available = (width - 24.0).max(0.0);
        let value = search.text_box.value();
        let caret_offset = canvas.text_width(
            &search.text_box.prefix(search.text_box.caret()),
            FontFace::Medium,
            7.0,
        );

        let rendered_x = text_x - (caret_offset - available + 1.0).max(0.0);
        let now = animation::millis();

        if now.saturating_sub(search.last_blink) > 500 {
            search.show_caret = !search.show_caret;
            search.last_blink = now;
        }

        let show_caret = search.show_caret && search.text_box.focused();

        canvas.scissor(text_x, y, available, SEARCH_HEIGHT, |canvas| {
            let (text, color) = if value.is_empty() {
                ("Search items...", style::text_muted(alpha))
            } else {
                (value.as_str(), style::text_primary(alpha))
            };

            canvas.text(
                Text::new(text, rendered_x, y + 4.5, 7.0)
                    .face(FontFace::Medium)
                    .color(color),
            );

            if show_caret {
                canvas.fill(
                    Fill::rect(rendered_x + caret_offset, y + 3.5, 0.75, 8.0)
                        .color(style::text_primary(alpha)),
                );
            }
        });

        canvas.fill(
            Fill::rect(x + 4.0, y + SEARCH_HEIGHT, width - 8.0, 0.5)
                .color(Color::WHITE.with_alpha(style::scale_alpha(18.0, alpha))),
        );
    }

    fn ensure_animations(&mut self, count: usize) {
        while self.selection_anims.len() < count {
            self.selection_anims
                .push(Animator::new(140.0, Ease::QuadOut));
            self.selection_init.push(false);
        }
    }

    fn popup_bounds(&self, viewport: [f32; 2], count: usize) -> [f32; 4] {
        let below_y = self.y + BUTTON_Y_OFFSET + BUTTON_HEIGHT + 3.0;
        let minimum = self.header() + ITEM_HEIGHT + DROPDOWN_PADDING * 2.0;

        let space_below = (viewport[1] - below_y - 8.0).max(minimum);
        let space_above = (self.y + BUTTON_Y_OFFSET - 8.0).max(minimum);

        const MAX_VISIBLE_ITEMS: usize = 12;

        let available = space_below.max(space_above);
        let rows = if self.search.is_some() {
            count.clamp(1, MAX_VISIBLE_ITEMS)
        } else {
            count.min(MAX_VISIBLE_ITEMS)
        };

        let height =
            (self.header() + rows as f32 * ITEM_HEIGHT + DROPDOWN_PADDING * 2.0).min(available);
        let y = if below_y + height + 8.0 > viewport[1] && self.y > viewport[1] - below_y {
            (self.y + BUTTON_Y_OFFSET - height - 3.0).max(6.0)
        } else {
            below_y
        };
        let width = self.width.clamp(40.0, (viewport[0] - 12.0).max(40.0));
        let x = self.x.clamp(6.0, (viewport[0] - width - 6.0).max(6.0));

        [x, y, width, height]
    }

    fn max_scroll(&self, viewport: [f32; 2], count: usize) -> f32 {
        let [_, _, _, height] = self.popup_bounds(viewport, count);

        (count as f32 * ITEM_HEIGHT - (height - self.header() - DROPDOWN_PADDING * 2.0)).max(0.0)
    }

    fn hovered_index(&self, x: f32, y: f32, bounds: [f32; 4], count: usize) -> Option<usize> {
        let [bx, by, bw, bh] = bounds;

        let header = self.header();

        if !hovering(
            x,
            y,
            bx,
            by + header + DROPDOWN_PADDING,
            bw,
            bh - header - DROPDOWN_PADDING * 2.0,
        ) {
            return None;
        }

        let relative = y - (by + header + DROPDOWN_PADDING) + self.scroll_y;
        let index = (relative / ITEM_HEIGHT).floor() as isize;

        if index >= 0 && (index as usize) < count {
            Some(index as usize)
        } else {
            None
        }
    }

    fn set_scroll_from_cursor(&mut self, cursor_y: f32, bounds: [f32; 4], max_scroll: f32) {
        let track_top = bounds[1] + self.header() + DROPDOWN_PADDING;
        let track_height = (bounds[3] - self.header() - DROPDOWN_PADDING * 2.0).max(1.0);

        let ratio = ((cursor_y - track_top - self.scrollbar_offset) / track_height).clamp(0.0, 1.0);

        self.target_scroll_y = ratio * max_scroll;
        self.scroll_y = self.target_scroll_y;
    }
}

fn smooth_pos(current: f32, target: f32, speed: f32) -> f32 {
    if current < 0.0 {
        return target;
    }

    let factor = 1.0 - (-animation::delta() / speed).exp();
    let result = current + (target - current) * factor;

    if (result - target).abs() < 0.05 {
        target
    } else {
        result
    }
}

fn marquee_offset(overflow: f32, since: u64) -> f32 {
    let elapsed = animation::millis().saturating_sub(since) as f32 / 1000.0;

    if elapsed < 0.6 {
        return 0.0;
    }

    let travel = overflow / 24.0;
    let cycle = travel * 2.0 + 1.2;
    let phase = (elapsed - 0.6) % cycle;

    if phase < travel {
        phase * 24.0
    } else if phase < travel + 0.6 {
        overflow
    } else if phase < travel * 2.0 + 0.6 {
        overflow - (phase - travel - 0.6) * 24.0
    } else {
        0.0
    }
}
