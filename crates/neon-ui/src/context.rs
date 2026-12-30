use std::{
    any::{Any, TypeId},
    collections::HashMap,
};

use neon_ui_render::{DrawList, GlyphStore, Image, Primitive};

use crate::{
    animation::Animations,
    font::FontSet,
    geometry::{Pos2, Rect, Vec2, vec2},
    id::Id,
    input::{Event, PointerButton},
    painter::Painter,
};

const MAX_FRAME_DELTA: f64 = 0.1;
const BUTTONS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Order {
    Background,
    Middle,
    Foreground,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pointer {
    pub position: Option<Pos2>,
    pub delta: Vec2,
    pub scroll: Vec2,
    pub(crate) down: [bool; BUTTONS],
    pub(crate) pressed: [bool; BUTTONS],
    pub(crate) released: [bool; BUTTONS],
    pub(crate) press_position: Option<Pos2>,
}

pub(crate) struct Layer {
    pub id: Id,
    pub order: Order,
    pub z: u64,
    pub interactive: bool,
    pub rect: Rect,
    pub current_rect: Rect,
    pub seen: bool,
    pub primitives: Vec<Primitive>,
}

pub struct Context {
    pub(crate) fonts: FontSet,
    pub(crate) pointer: Pointer,
    pub(crate) layers: Vec<Layer>,
    pub(crate) active: Option<Id>,
    pub(crate) active_button: usize,
    pub(crate) focus: Option<Id>,
    pub(crate) key_events: Vec<Event>,
    pub(crate) frame: u64,
    screen: Rect,
    time: f64,
    delta: f32,
    next_z: u64,
    animations: Animations,
    data: HashMap<(Id, TypeId), Box<dyn Any + Send>>,
    shapes: Vec<[f32; 4]>,
    images: Vec<Image>,
    list: DrawList,
}

impl Pointer {
    pub fn pressed(&self, button: PointerButton) -> bool {
        index(button).is_some_and(|index| self.pressed[index])
    }

    pub fn released(&self, button: PointerButton) -> bool {
        index(button).is_some_and(|index| self.released[index])
    }

    pub fn down(&self, button: PointerButton) -> bool {
        index(button).is_some_and(|index| self.down[index])
    }

    pub fn press_position(&self) -> Option<Pos2> {
        self.press_position
    }
}

impl Context {
    pub fn new(fonts: FontSet) -> Self {
        Self {
            fonts,
            pointer: Pointer::default(),
            layers: Vec::new(),
            active: None,
            active_button: 0,
            focus: None,
            key_events: Vec::new(),
            frame: 0,
            screen: Rect::default(),
            time: 0.0,
            delta: 0.0,
            next_z: 0,
            animations: Animations::default(),
            data: HashMap::new(),
            shapes: Vec::new(),
            images: Vec::new(),
            list: DrawList::default(),
        }
    }

    pub fn glyph_store(&self) -> &GlyphStore {
        self.fonts.store()
    }

    pub fn screen_rect(&self) -> Rect {
        self.screen
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn delta_time(&self) -> f32 {
        self.delta
    }

    pub fn pointer(&self) -> &Pointer {
        &self.pointer
    }

    pub fn key_events(&self) -> &[Event] {
        &self.key_events
    }

    pub fn painter(&mut self, id: Id, order: Order) -> Painter<'_> {
        let screen = self.screen;
        let layer = self.begin_layer(id, order, true);

        self.end_layer(layer, screen);

        Painter {
            context: self,
            layer,
            clip: screen,
            soft_mask: Primitive::UNMASKED,
            opacity: 1.0,
        }
    }

    pub(crate) fn push_shapes(&mut self, rects: &[[f32; 4]]) -> u32 {
        let first = self.shapes.len() as u32;

        self.shapes.extend_from_slice(rects);

        first
    }

    pub(crate) fn push_image(&mut self, image: &Image) -> u32 {
        self.images.push(image.clone());
        self.images.len() as u32 - 1
    }

    pub fn wants_text(&self) -> bool {
        self.focus.is_some()
    }

    pub fn surrender_focus(&mut self) {
        self.focus = None;
    }

    pub fn animate_bool(
        &mut self,
        id: Id,
        target: bool,
        seconds: f32,
        easing: fn(f32) -> f32,
    ) -> f32 {
        let linear = self
            .animations
            .animate(id, target, seconds, self.delta, self.frame);

        easing(linear)
    }

    pub fn data<T: Clone + 'static>(&self, id: Id) -> Option<T> {
        self.data
            .get(&(id, TypeId::of::<T>()))
            .and_then(|value| value.downcast_ref::<T>())
            .cloned()
    }

    pub fn set_data<T: Send + 'static>(&mut self, id: Id, value: T) {
        self.data.insert((id, TypeId::of::<T>()), Box::new(value));
    }

    pub fn layer_at(&self, position: Pos2) -> Option<Id> {
        self.layers
            .iter()
            .filter(|layer| layer.interactive && layer.rect.contains(position))
            .max_by_key(|layer| layer.z)
            .map(|layer| layer.id)
    }

    pub fn pressed_outside(&self, layer: Id) -> bool {
        let pressed = self.pointer.pressed.iter().any(|pressed| *pressed);

        pressed
            && self
                .pointer
                .press_position
                .is_some_and(|position| self.layer_at(position) != Some(layer))
    }

    pub fn begin_frame(&mut self, screen: Rect, time: f64, events: Vec<Event>) {
        self.delta = if self.frame == 0 {
            0.0
        } else {
            (time - self.time).clamp(0.0, MAX_FRAME_DELTA) as f32
        };
        self.time = time;
        self.screen = screen;

        for layer in &mut self.layers {
            layer.seen = false;
            layer.rect = layer.current_rect;
            layer.primitives.clear();
        }

        for event in events {
            self.absorb(event);
        }

        self.raise_pressed_layer();
    }

    pub fn draw_list(&self) -> &DrawList {
        &self.list
    }

    pub fn end_frame(&mut self) -> &DrawList {
        self.layers.retain(|layer| layer.seen);
        self.layers.sort_by_key(|layer| layer.z);

        self.list.clear();
        self.list.time = self.time as f32;
        self.list.shapes.append(&mut self.shapes);
        self.list.images.append(&mut self.images);

        for layer in &self.layers {
            self.list.primitives.extend_from_slice(&layer.primitives);
        }

        if !self.pointer.down.iter().any(|down| *down) {
            self.active = None;
        }

        self.pointer.pressed = [false; BUTTONS];
        self.pointer.released = [false; BUTTONS];
        self.pointer.delta = vec2(0.0, 0.0);
        self.pointer.scroll = vec2(0.0, 0.0);
        self.key_events.clear();
        self.animations.prune(self.frame);
        self.frame += 1;

        &self.list
    }

    pub(crate) fn begin_layer(&mut self, id: Id, order: Order, interactive: bool) -> usize {
        let existing = self.layers.iter().position(|layer| layer.id == id);

        let index = existing.unwrap_or_else(|| {
            self.next_z += 1;

            self.layers.push(Layer {
                id,
                order,
                z: stacking(order, self.next_z),
                interactive,
                rect: Rect::default(),
                current_rect: Rect::default(),
                seen: false,
                primitives: Vec::new(),
            });

            self.layers.len() - 1
        });

        let layer = &mut self.layers[index];

        layer.seen = true;
        layer.interactive = interactive;

        index
    }

    pub(crate) fn end_layer(&mut self, index: usize, rect: Rect) {
        self.layers[index].current_rect = rect;
    }

    pub(crate) fn push_primitive(&mut self, layer: usize, primitive: Primitive) -> usize {
        let primitives = &mut self.layers[layer].primitives;

        primitives.push(primitive);

        primitives.len() - 1
    }

    pub(crate) fn replace_primitive(&mut self, layer: usize, slot: usize, primitive: Primitive) {
        self.layers[layer].primitives[slot] = primitive;
    }

    fn absorb(&mut self, event: Event) {
        match event {
            Event::PointerMoved(position) => {
                if let Some(previous) = self.pointer.position {
                    self.pointer.delta += position - previous;
                }

                self.pointer.position = Some(position);
            }

            Event::PointerGone => self.pointer.position = None,

            Event::PointerButton {
                pos,
                button,
                pressed,
            } => {
                self.pointer.position = Some(pos);

                if let Some(index) = index(button) {
                    self.pointer.down[index] = pressed;

                    if pressed {
                        self.pointer.pressed[index] = true;
                        self.pointer.press_position = Some(pos);
                    } else {
                        self.pointer.released[index] = true;
                    }
                }
            }

            Event::Scroll(amount) => self.pointer.scroll += amount,

            Event::WindowFocused(false) => {
                self.pointer.down = [false; BUTTONS];
                self.focus = None;
            }

            Event::WindowFocused(true) => {}
            key_or_text => self.key_events.push(key_or_text),
        }
    }

    fn raise_pressed_layer(&mut self) {
        if !self.pointer.pressed.iter().any(|pressed| *pressed) {
            return;
        }

        let Some(position) = self.pointer.press_position else {
            return;
        };
        let Some(id) = self.layer_at(position) else {
            return;
        };

        self.next_z += 1;

        let z = self.next_z;

        if let Some(layer) = self
            .layers
            .iter_mut()
            .find(|layer| layer.id == id && layer.order == Order::Middle)
        {
            layer.z = stacking(Order::Middle, z);
        }
    }
}

fn stacking(order: Order, counter: u64) -> u64 {
    ((order as u64) << 48) | counter
}

fn index(button: PointerButton) -> Option<usize> {
    match button {
        PointerButton::Primary => Some(0),
        PointerButton::Secondary => Some(1),
        PointerButton::Middle => Some(2),
        _ => None,
    }
}
