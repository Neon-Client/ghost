use std::hash::Hash;

use crate::{
    color::Color,
    context::{Context, Order, Pointer},
    edit::apply_events,
    font::FontId,
    geometry::{Pos2, Rect, Vec2, pos2, vec2},
    id::Id,
    input::Event,
    painter::{Align2, Painter, Radii, RectStyle},
};

const UNBOUNDED: f32 = 1.0e5;
const SCROLL_STEP: f32 = 36.0;
const SCROLL_FADE: f32 = 12.0;
const CARET_BLINK_HERTZ: f64 = 1.0;
const CARET_WIDTH: f32 = 1.0;
const CLICK_DRAG_THRESHOLD: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sense {
    Hover,
    Click,
    ClickAndDrag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Down,
    Right,
    RightToLeft,
}

#[derive(Clone, Copy, Debug)]
pub struct Spacing {
    pub item_spacing: Vec2,
    pub interact_height: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Response {
    pub id: Id,
    pub rect: Rect,
    hovered: bool,
    clicked: bool,
    secondary_clicked: bool,
    dragged: bool,
    pressed: bool,
    pointer_position: Option<Pos2>,
    drag_delta: Vec2,
    changed: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct FrameStyle {
    pub fill: Color,
    pub radii: Radii,
    pub margin: Vec2,
    pub outline: Option<(Color, f32)>,
    pub shadow: Option<(Color, f32)>,
}

#[derive(Clone, Copy, Debug)]
pub struct TextEditStyle {
    pub font: FontId,
    pub text: Color,
    pub hint: Color,
    pub fill: Color,
    pub border: Color,
    pub focus_border: Color,
    pub caret: Color,
    pub radius: f32,
    pub padding: Vec2,
}

#[derive(Clone, Copy, Default)]
struct ScrollState {
    offset: f32,
    content_height: f32,
    known: bool,
}

struct ChildLayout {
    region: Rect,
    direction: Direction,
    wrap: bool,
    clip: Rect,
    soft_mask: [f32; 4],
}

pub struct Ui<'a> {
    context: &'a mut Context,
    layer: usize,
    layer_id: Id,
    id: Id,
    clip: Rect,
    soft_mask: [f32; 4],
    region: Rect,
    cursor: Pos2,
    used: Option<Rect>,
    direction: Direction,
    row_height: f32,
    wrap: bool,
    opacity: f32,
    counter: u64,
    area_move: Vec2,
    pub spacing: Spacing,
}

impl Default for Spacing {
    fn default() -> Self {
        Self {
            item_spacing: vec2(8.0, 6.0),
            interact_height: 26.0,
        }
    }
}

impl Response {
    pub fn hovered(&self) -> bool {
        self.hovered
    }

    pub fn clicked(&self) -> bool {
        self.clicked
    }

    pub fn secondary_clicked(&self) -> bool {
        self.secondary_clicked
    }

    pub fn dragged(&self) -> bool {
        self.dragged
    }

    pub fn is_pointer_button_down_on(&self) -> bool {
        self.pressed
    }

    pub fn interact_pointer_pos(&self) -> Option<Pos2> {
        self.pointer_position
    }

    pub fn drag_delta(&self) -> Vec2 {
        self.drag_delta
    }

    pub fn changed(&self) -> bool {
        self.changed
    }

    pub fn mark_changed(&mut self) {
        self.changed = true;
    }
}

impl FrameStyle {
    pub fn new(fill: Color, radii: impl Into<Radii>, margin: Vec2) -> Self {
        Self {
            fill,
            radii: radii.into(),
            margin,
            outline: None,
            shadow: None,
        }
    }

    pub fn outlined(mut self, color: Color, width: f32) -> Self {
        self.outline = Some((color, width));
        self
    }

    pub fn shadowed(mut self, color: Color, radius: f32) -> Self {
        self.shadow = Some((color, radius));
        self
    }
}

impl<'a> Ui<'a> {
    pub(crate) fn root(
        context: &'a mut Context,
        layer: usize,
        layer_id: Id,
        region: Rect,
        opacity: f32,
    ) -> Self {
        let clip = context.screen_rect();

        Self {
            context,
            layer,
            layer_id,
            id: layer_id,
            clip,
            soft_mask: neon_ui_render::Primitive::UNMASKED,
            region,
            cursor: region.min,
            used: None,
            direction: Direction::Down,
            row_height: 0.0,
            wrap: false,
            opacity,
            counter: 0,
            area_move: vec2(0.0, 0.0),
            spacing: Spacing::default(),
        }
    }

    pub(crate) fn used_rect(&self) -> Option<Rect> {
        self.used
    }

    pub(crate) fn area_movement(&self) -> Vec2 {
        self.area_move
    }

    pub fn area<R>(&mut self, area: Area, content: impl FnOnce(&mut Ui) -> R) -> AreaOutput<R> {
        area.show(&mut *self.context, content)
    }

    pub fn pressed_outside(&self, layer: Id) -> bool {
        self.context.pressed_outside(layer)
    }

    pub fn reveal(&mut self, salt: impl Hash, openness: f32, content: impl FnOnce(&mut Ui)) {
        if openness <= 0.0 {
            return;
        }

        let id = self.id.with(salt).with("reveal");
        let known: Option<f32> = self.context.data(id);
        let region = self.remaining_region();
        let visible = known.map_or(0.0, |height| height * openness.min(1.0));

        let clip = if openness < 1.0 {
            self.clip.intersect(Rect::from_min_size(
                region.min,
                vec2(region.width(), visible),
            ))
        } else {
            self.clip
        };

        let ((), used) = self.child_with(
            ChildLayout {
                region,
                direction: self.direction,
                wrap: false,
                clip,
                soft_mask: self.soft_mask,
            },
            content,
        );

        let height = used.map_or(0.0, |rect| rect.bottom() - region.top());

        self.context.set_data(id, height);

        let shown = if openness < 1.0 { visible } else { height };

        self.finish_child(Some(Rect::from_min_size(
            region.min,
            vec2(region.width(), shown),
        )));
    }

    pub fn scope_id(&self) -> Id {
        self.id
    }

    pub fn screen_rect(&self) -> Rect {
        self.context.screen_rect()
    }

    pub fn time(&self) -> f64 {
        self.context.time()
    }

    pub fn pointer(&self) -> &Pointer {
        self.context.pointer()
    }

    pub fn key_events(&self) -> &[Event] {
        &self.context.key_events
    }

    pub fn cursor(&self) -> Pos2 {
        self.cursor
    }

    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.0, 1.0);
    }

    pub fn clip_rect(&self) -> Rect {
        self.clip
    }

    pub fn available_width(&self) -> f32 {
        match self.direction {
            Direction::Down => self.region.width(),
            Direction::Right => (self.region.right() - self.cursor.x).max(0.0),
            Direction::RightToLeft => (self.cursor.x - self.region.left()).max(0.0),
        }
    }

    pub fn set_width(&mut self, width: f32) {
        self.region.max.x = self.region.min.x + width;
    }

    pub fn move_area(&mut self, delta: Vec2) {
        self.area_move += delta;
    }

    pub fn painter(&mut self) -> Painter<'_> {
        Painter {
            context: &mut *self.context,
            layer: self.layer,
            clip: self.clip,
            soft_mask: self.soft_mask,
            opacity: self.opacity,
        }
    }

    pub fn measure(&mut self, text: &str, font: FontId) -> Vec2 {
        self.context.fonts.measure(text, font)
    }

    pub fn animate_bool(
        &mut self,
        id: Id,
        target: bool,
        seconds: f32,
        easing: fn(f32) -> f32,
    ) -> f32 {
        self.context.animate_bool(id, target, seconds, easing)
    }

    pub fn data<T: Clone + 'static>(&self, id: Id) -> Option<T> {
        self.context.data(id)
    }

    pub fn set_data<T: Send + 'static>(&mut self, id: Id, value: T) {
        self.context.set_data(id, value);
    }

    pub fn has_focus(&self, id: Id) -> bool {
        self.context.focus == Some(id)
    }

    pub fn request_focus(&mut self, id: Id) {
        self.context.focus = Some(id);
    }

    pub fn surrender_focus(&mut self) {
        self.context.focus = None;
    }

    pub fn add_space(&mut self, amount: f32) {
        match self.direction {
            Direction::Down => {
                self.cursor.y += amount + self.spacing.item_spacing.y;
            }

            Direction::Right => self.cursor.x += amount + self.spacing.item_spacing.x,
            Direction::RightToLeft => self.cursor.x -= amount + self.spacing.item_spacing.x,
        }
    }

    pub fn allocate_exact_size(&mut self, size: Vec2, sense: Sense) -> (Rect, Response) {
        let rect = self.place(size);
        let id = self.next_id();

        let response = self.interact(rect, id, sense);

        (rect, response)
    }

    pub fn allocate_space(&mut self, size: Vec2) -> Rect {
        self.place(size)
    }

    pub fn interact(&mut self, rect: Rect, id: Id, sense: Sense) -> Response {
        let pointer = *self.context.pointer();
        let reachable = |context: &Context, clip: Rect, layer_id: Id, position: Pos2| {
            rect.contains(position)
                && clip.contains(position)
                && context.layer_at(position) == Some(layer_id)
        };

        let hovered = pointer
            .position
            .is_some_and(|position| reachable(self.context, self.clip, self.layer_id, position))
            && self.context.active.is_none_or(|active| active == id);

        if sense != Sense::Hover
            && self.context.active.is_none()
            && let Some(position) = pointer.press_position()
            && let Some(button) = [0, 1].into_iter().find(|index| pointer.pressed[*index])
            && reachable(self.context, self.clip, self.layer_id, position)
        {
            self.context.active = Some(id);
            self.context.active_button = button;
        }

        let owns = self.context.active == Some(id);
        let button = self.context.active_button;
        let inside = pointer
            .position
            .is_some_and(|position| rect.contains(position));
        let moved_far = sense == Sense::ClickAndDrag
            && pointer
                .press_position()
                .zip(pointer.position)
                .is_some_and(|(origin, current)| {
                    let offset = current - origin;

                    offset.x.hypot(offset.y) > CLICK_DRAG_THRESHOLD
                });

        let released = owns && pointer.released[button] && inside && !moved_far;

        Response {
            id,
            rect,
            hovered,
            clicked: released && button == 0,
            secondary_clicked: released && button == 1,
            dragged: owns && sense == Sense::ClickAndDrag && button == 0 && pointer.down[0],
            pressed: owns && pointer.down[button],
            pointer_position: if owns { pointer.position } else { None },
            drag_delta: if owns { pointer.delta } else { vec2(0.0, 0.0) },
            changed: false,
        }
    }

    pub fn push_id<R>(&mut self, salt: impl Hash, content: impl FnOnce(&mut Ui) -> R) -> R {
        let id = self.id.with(salt);

        self.scoped(id, content)
    }

    pub fn scope<R>(&mut self, content: impl FnOnce(&mut Ui) -> R) -> R {
        let id = self.next_id();

        self.scoped(id, content)
    }

    pub fn horizontal<R>(&mut self, content: impl FnOnce(&mut Ui) -> R) -> R {
        let region = self.remaining_region();

        let (result, used) = self.child(region, Direction::Right, false, content);

        self.finish_child(used);

        result
    }

    pub fn horizontal_wrapped<R>(&mut self, content: impl FnOnce(&mut Ui) -> R) -> R {
        let region = self.remaining_region();

        let (result, used) = self.child(region, Direction::Right, true, content);

        self.finish_child(used);

        result
    }

    pub fn right_to_left<R>(&mut self, content: impl FnOnce(&mut Ui) -> R) -> R {
        let region = self.remaining_region();

        let (result, used) = self.child(region, Direction::RightToLeft, false, content);

        self.finish_child(used);

        result
    }

    pub fn frame<R>(&mut self, style: FrameStyle, content: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
        let outer = self.remaining_region();
        let inner = Rect::from_min_max(
            outer.min + style.margin,
            pos2(outer.max.x - style.margin.x, outer.max.y),
        );
        let slot = self.painter().reserve();

        let (result, used) = self.child(inner, Direction::Down, false, content);

        let content_bottom = used.map_or(inner.top(), |rect| rect.bottom());
        let rect = Rect::from_min_max(
            outer.min,
            pos2(outer.max.x, content_bottom + style.margin.y),
        );

        let mut rect_style = RectStyle::filled(style.fill, style.radii);

        rect_style.outline = style.outline;
        rect_style.shadow = style.shadow;

        self.painter().fill_slot(slot, rect, &rect_style);
        self.finish_child(Some(rect));

        (result, rect)
    }

    pub fn scroll_area(
        &mut self,
        salt: impl Hash,
        max_height: f32,
        content: impl FnOnce(&mut Ui),
    ) -> f32 {
        let id = self.id.with(salt).with("scroll");
        let mut state: ScrollState = self.context.data(id).unwrap_or_default();

        let height = if state.known {
            state.content_height.min(max_height)
        } else {
            max_height
        };
        let view = Rect::from_min_size(self.cursor, vec2(self.available_width(), height));
        let overflow = (state.content_height - height).max(0.0);

        let scrolling = self.context.pointer().position.is_some_and(|position| {
            view.contains(position)
                && self.clip.contains(position)
                && self.context.layer_at(position) == Some(self.layer_id)
        });

        if scrolling {
            state.offset -= self.context.pointer().scroll.y * SCROLL_STEP;
        }

        state.offset = state.offset.clamp(0.0, overflow);

        let region = Rect::from_min_max(
            pos2(view.left(), view.top() - state.offset),
            pos2(view.right(), view.top() - state.offset + UNBOUNDED),
        );
        let clip = self.clip.intersect(view);
        let mask = if overflow > 0.0 {
            [
                view.top(),
                view.top() + SCROLL_FADE,
                view.bottom() - SCROLL_FADE,
                view.bottom(),
            ]
        } else {
            self.soft_mask
        };

        let ((), used) = self.child_with(
            ChildLayout {
                region,
                direction: Direction::Down,
                wrap: false,
                clip,
                soft_mask: mask,
            },
            content,
        );

        state.content_height = used.map_or(0.0, |rect| rect.height());
        state.known = true;

        self.context.set_data(id, state);
        self.finish_child(Some(view));

        state.content_height
    }

    pub fn label(&mut self, text: &str, font: FontId, color: Color) -> Response {
        let size = self.measure(text, font);
        let (rect, response) = self.allocate_exact_size(size, Sense::Hover);

        self.painter()
            .text(rect.left_top(), Align2::LEFT_TOP, text, font, color);

        response
    }

    pub fn text_edit(
        &mut self,
        text: &mut String,
        hint: &str,
        width: f32,
        style: &TextEditStyle,
    ) -> Response {
        let height = self.context.fonts.line_height(style.font) + style.padding.y * 2.0;
        let (rect, mut response) = self.allocate_exact_size(vec2(width, height), Sense::Click);
        let caret_id = response.id.with("caret");
        let scroll_id = response.id.with("scroll");
        let mut caret: usize = self.context.data(caret_id).unwrap_or(0);
        let mut scroll: f32 = self.context.data(scroll_id).unwrap_or(0.0);
        let inner = Rect::from_min_max(rect.min + style.padding, rect.max - style.padding);

        if response.clicked() {
            self.context.focus = Some(response.id);

            let origin = inner.left() - scroll;
            let x = self
                .context
                .pointer()
                .position
                .map_or(0.0, |position| position.x);

            caret = self.caret_at(text, style.font, x - origin);
        } else if self.context.focus == Some(response.id)
            && self
                .context
                .pointer()
                .pressed(crate::input::PointerButton::Primary)
            && self
                .context
                .pointer()
                .press_position()
                .is_some_and(|position| !rect.contains(position))
        {
            self.context.focus = None;
        }

        let focused = self.context.focus == Some(response.id);

        if focused {
            let events = std::mem::take(&mut self.context.key_events);
            let outcome = apply_events(text, &mut caret, &events);

            self.context.key_events = events;

            if outcome.changed {
                response.mark_changed();
            }

            if outcome.submitted || outcome.cancelled {
                self.context.focus = None;
            }
        }

        let focused = self.context.focus == Some(response.id);
        let shaped = self.context.fonts.shape(text, style.font.weight);
        let caret = caret.min(shaped.glyphs.len());

        let caret_x = shaped
            .glyphs
            .get(caret)
            .map_or(shaped.width, |glyph| glyph.x)
            * style.font.size;

        if caret_x - scroll > inner.width() - CARET_WIDTH {
            scroll = caret_x - inner.width() + CARET_WIDTH;
        } else if caret_x - scroll < 0.0 {
            scroll = caret_x;
        }

        scroll = scroll.max(0.0);

        self.context.set_data(caret_id, caret);
        self.context.set_data(scroll_id, scroll);

        let border = if focused {
            style.focus_border
        } else {
            style.border
        };
        let blink_on = ((self.context.time() * CARET_BLINK_HERTZ * 2.0) as u64).is_multiple_of(2);
        let font = style.font;
        let text_color = style.text;
        let hint_color = style.hint;
        let caret_color = style.caret;
        let content = text.clone();
        let hint = hint.to_owned();

        let mut painter = self.painter();

        painter.rect(
            rect,
            &RectStyle::filled(style.fill, style.radius).outlined(border, 1.0),
        );

        let mut clipped = painter.with_clip_rect(inner);
        let origin = pos2(inner.left() - scroll, inner.top());

        if content.is_empty() {
            clipped.text(origin, Align2::LEFT_TOP, &hint, font, hint_color);
        } else {
            clipped.text(origin, Align2::LEFT_TOP, &content, font, text_color);
        }

        if focused && blink_on {
            clipped.rect_filled(
                Rect::from_min_size(
                    pos2(origin.x + caret_x, inner.top()),
                    vec2(CARET_WIDTH, inner.height()),
                ),
                0.0,
                caret_color,
            );
        }

        response
    }

    fn caret_at(&mut self, text: &str, font: FontId, x: f32) -> usize {
        let shaped = self.context.fonts.shape(text, font.weight);
        let mut best = (shaped.glyphs.len(), f32::MAX);

        for index in 0..=shaped.glyphs.len() {
            let boundary = shaped
                .glyphs
                .get(index)
                .map_or(shaped.width, |glyph| glyph.x)
                * font.size;
            let distance = (boundary - x).abs();

            if distance < best.1 {
                best = (index, distance);
            }
        }

        best.0
    }

    fn next_id(&mut self) -> Id {
        self.counter += 1;

        self.id.with(self.counter)
    }

    fn remaining_region(&self) -> Rect {
        Rect::from_min_max(
            pos2(
                match self.direction {
                    Direction::RightToLeft => self.region.left(),
                    _ => self.cursor.x,
                },
                self.cursor.y,
            ),
            pos2(
                match self.direction {
                    Direction::RightToLeft => self.cursor.x,
                    _ => self.region.right(),
                },
                self.cursor.y + UNBOUNDED,
            ),
        )
    }

    fn scoped<R>(&mut self, id: Id, content: impl FnOnce(&mut Ui) -> R) -> R {
        let region = self.remaining_region();
        let direction = self.direction;
        let wrap = self.wrap;

        let (result, used) = self.child_with_id(
            id,
            ChildLayout {
                region,
                direction,
                wrap,
                clip: self.clip,
                soft_mask: self.soft_mask,
            },
            content,
        );

        self.finish_child(used);

        result
    }

    fn child<R>(
        &mut self,
        region: Rect,
        direction: Direction,
        wrap: bool,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> (R, Option<Rect>) {
        self.child_with(
            ChildLayout {
                region,
                direction,
                wrap,
                clip: self.clip,
                soft_mask: self.soft_mask,
            },
            content,
        )
    }

    fn child_with<R>(
        &mut self,
        layout: ChildLayout,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> (R, Option<Rect>) {
        let id = self.next_id();

        self.child_with_id(id, layout, content)
    }

    fn child_with_id<R>(
        &mut self,
        id: Id,
        layout: ChildLayout,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> (R, Option<Rect>) {
        let ChildLayout {
            region,
            direction,
            wrap,
            clip,
            soft_mask,
        } = layout;

        let cursor = match direction {
            Direction::RightToLeft => pos2(region.right(), region.top()),
            _ => region.min,
        };

        let mut child = Ui {
            context: &mut *self.context,
            layer: self.layer,
            layer_id: self.layer_id,
            id,
            clip,
            soft_mask,
            region,
            cursor,
            used: None,
            direction,
            row_height: 0.0,
            wrap,
            opacity: self.opacity,
            counter: 0,
            area_move: vec2(0.0, 0.0),
            spacing: self.spacing,
        };

        let result = content(&mut child);

        if direction != Direction::Down
            && let Some(used) = child.used
        {
            let minimum = child.spacing.interact_height;

            if used.height() < minimum {
                child.cover(Rect::from_min_size(used.min, vec2(used.width(), minimum)));
            }
        }

        let used = child.used;
        let moved = child.area_move;

        self.area_move += moved;

        (result, used)
    }

    fn finish_child(&mut self, used: Option<Rect>) {
        let Some(rect) = used else {
            return;
        };

        self.cover(rect);

        match self.direction {
            Direction::Down => {
                self.cursor.y = rect.bottom() + self.spacing.item_spacing.y;
            }

            Direction::Right => {
                self.cursor.x = rect.right() + self.spacing.item_spacing.x;
                self.row_height = self.row_height.max(rect.height());
            }

            Direction::RightToLeft => {
                self.cursor.x = rect.left() - self.spacing.item_spacing.x;
                self.row_height = self.row_height.max(rect.height());
            }
        }
    }

    fn place(&mut self, size: Vec2) -> Rect {
        let minimum = self.spacing.interact_height;
        let rect = match self.direction {
            Direction::Down => {
                let rect = Rect::from_min_size(self.cursor, size);

                self.cursor.y += size.y + self.spacing.item_spacing.y;

                rect
            }

            Direction::Right => {
                if self.wrap
                    && self.cursor.x + size.x > self.region.right() + 0.01
                    && self.cursor.x > self.region.left()
                {
                    self.cursor.x = self.region.left();
                    self.cursor.y += self.row_height.max(minimum) + self.spacing.item_spacing.y;
                    self.row_height = 0.0;
                }

                let top = self.cursor.y + ((minimum - size.y) * 0.5).max(0.0);
                let rect = Rect::from_min_size(pos2(self.cursor.x, top), size);

                self.cursor.x += size.x + self.spacing.item_spacing.x;
                self.row_height = self.row_height.max(size.y);

                rect
            }

            Direction::RightToLeft => {
                let top = self.cursor.y + ((minimum - size.y) * 0.5).max(0.0);
                let rect = Rect::from_min_size(pos2(self.cursor.x - size.x, top), size);

                self.cursor.x -= size.x + self.spacing.item_spacing.x;
                self.row_height = self.row_height.max(size.y);

                rect
            }
        };

        self.cover(rect);

        rect
    }

    fn cover(&mut self, rect: Rect) {
        self.used = Some(self.used.map_or(rect, |used| used.union(rect)));
    }
}

pub struct Area {
    id: Id,
    order: Order,
    default_position: Pos2,
    fixed_position: Option<Pos2>,
    interactable: bool,
    opacity: f32,
    offset: Vec2,
}

pub struct AreaOutput<R> {
    pub inner: R,
    pub rect: Rect,
}

impl Area {
    pub fn new(id: Id) -> Self {
        Self {
            id,
            order: Order::Middle,
            default_position: pos2(0.0, 0.0),
            fixed_position: None,
            interactable: true,
            opacity: 1.0,
            offset: vec2(0.0, 0.0),
        }
    }

    pub fn order(mut self, order: Order) -> Self {
        self.order = order;
        self
    }

    pub fn default_pos(mut self, position: Pos2) -> Self {
        self.default_position = position;
        self
    }

    pub fn fixed_pos(mut self, position: Pos2) -> Self {
        self.fixed_position = Some(position);
        self
    }

    pub fn interactable(mut self, interactable: bool) -> Self {
        self.interactable = interactable;
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    pub fn offset(mut self, offset: Vec2) -> Self {
        self.offset = offset;
        self
    }

    pub fn show<R>(
        self,
        context: &mut Context,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> AreaOutput<R> {
        let position_id = self.id.with("position");
        let position = self
            .fixed_position
            .or_else(|| context.data::<Pos2>(position_id))
            .unwrap_or(self.default_position);
        let drawn = position + self.offset;
        let screen = context.screen_rect();
        let layer = context.begin_layer(self.id, self.order, self.interactable);

        let region = Rect::from_min_size(drawn, vec2(screen.width().max(1.0), UNBOUNDED));

        let mut ui = Ui::root(context, layer, self.id, region, self.opacity);

        let inner = content(&mut ui);

        let rect = ui.used_rect().unwrap_or(Rect::from_point(drawn));
        let moved = ui.area_movement();

        context.end_layer(layer, rect);

        if self.fixed_position.is_none() {
            context.set_data(position_id, position + moved);
        }

        AreaOutput { inner, rect }
    }
}
