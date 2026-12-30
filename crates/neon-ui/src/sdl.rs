use std::{
    ffi::CStr,
    sync::atomic::{AtomicBool, Ordering},
};

use parking_lot::Mutex;
use sdl3_sys::{
    events::{
        SDL_EVENT_KEY_DOWN, SDL_EVENT_KEY_UP, SDL_EVENT_MOUSE_BUTTON_DOWN,
        SDL_EVENT_MOUSE_BUTTON_UP, SDL_EVENT_MOUSE_MOTION, SDL_EVENT_MOUSE_WHEEL,
        SDL_EVENT_TEXT_INPUT, SDL_EVENT_WINDOW_FOCUS_GAINED, SDL_EVENT_WINDOW_FOCUS_LOST,
        SDL_EVENT_WINDOW_MOUSE_LEAVE, SDL_Event, SDL_EventType,
    },
    keycode::{
        SDL_KMOD_CTRL, SDL_KMOD_SHIFT, SDL_Keycode, SDLK_A, SDLK_BACKSPACE, SDLK_C, SDLK_DELETE,
        SDLK_DOWN, SDLK_END, SDLK_ESCAPE, SDLK_F, SDLK_HOME, SDLK_KP_ENTER, SDLK_LEFT,
        SDLK_PAGEDOWN, SDLK_PAGEUP, SDLK_RETURN, SDLK_RIGHT, SDLK_TAB, SDLK_UP, SDLK_V, SDLK_X,
    },
    mouse::{
        SDL_BUTTON_LEFT, SDL_BUTTON_MIDDLE, SDL_BUTTON_RIGHT, SDL_BUTTON_X1, SDL_BUTTON_X2,
        SDL_MOUSEWHEEL_FLIPPED,
    },
};

use crate::{
    geometry::{pos2, vec2},
    input::{Event, Key, Modifiers, PointerButton},
};

pub struct Frame {
    pub events: Vec<Event>,
}

pub struct UiInput {
    events: Mutex<Vec<Event>>,
    wants_text: AtomicBool,
}

impl UiInput {
    pub const fn new() -> Self {
        Self {
            events: Mutex::new(Vec::new()),
            wants_text: AtomicBool::new(false),
        }
    }

    pub fn drain(&self) -> Frame {
        Frame {
            events: std::mem::take(&mut *self.events.lock()),
        }
    }

    pub fn push(&self, event: Event) {
        self.events.lock().push(event);
    }

    pub fn wants_text(&self) -> bool {
        self.wants_text.load(Ordering::Relaxed)
    }

    pub fn set_wants_text(&self, wants: bool) {
        self.wants_text.store(wants, Ordering::Relaxed);
    }

    pub unsafe fn observe(&self, event: &SDL_Event, pixel_density: f32) {
        let kind = SDL_EventType(unsafe { event.r#type });
        let mut events = self.events.lock();

        match kind {
            SDL_EVENT_MOUSE_MOTION => {
                let motion = unsafe { event.motion };

                events.push(Event::PointerMoved(pos2(
                    motion.x * pixel_density,
                    motion.y * pixel_density,
                )));
            }

            SDL_EVENT_MOUSE_BUTTON_DOWN | SDL_EVENT_MOUSE_BUTTON_UP => {
                let button = unsafe { event.button };

                if let Some(pointer) = pointer_button(button.button) {
                    events.push(Event::PointerButton {
                        pos: pos2(button.x * pixel_density, button.y * pixel_density),
                        button: pointer,
                        pressed: button.down,
                    });
                }
            }

            SDL_EVENT_MOUSE_WHEEL => {
                let wheel = unsafe { event.wheel };
                let direction = if wheel.direction == SDL_MOUSEWHEEL_FLIPPED {
                    -1.0
                } else {
                    1.0
                };

                events.push(Event::Scroll(vec2(-wheel.x, wheel.y) * direction));
            }

            SDL_EVENT_KEY_DOWN | SDL_EVENT_KEY_UP => {
                let key = unsafe { event.key };

                if let Some(named) = named_key(key.key) {
                    events.push(Event::Key {
                        key: named,
                        pressed: key.down,
                        modifiers: Modifiers {
                            ctrl: key.r#mod & SDL_KMOD_CTRL != 0,
                            shift: key.r#mod & SDL_KMOD_SHIFT != 0,
                        },
                    });
                }
            }

            SDL_EVENT_TEXT_INPUT => {
                let text = unsafe { event.text }.text;

                if text.is_null() {
                    return;
                }

                let text = unsafe { CStr::from_ptr(text) }.to_string_lossy();

                if !text.is_empty() && !text.chars().any(char::is_control) {
                    events.push(Event::Text(text.into_owned()));
                }
            }

            SDL_EVENT_WINDOW_MOUSE_LEAVE => events.push(Event::PointerGone),
            SDL_EVENT_WINDOW_FOCUS_GAINED => events.push(Event::WindowFocused(true)),
            SDL_EVENT_WINDOW_FOCUS_LOST => events.push(Event::WindowFocused(false)),
            _ => {}
        }
    }
}

impl Default for UiInput {
    fn default() -> Self {
        Self::new()
    }
}

fn pointer_button(button: u8) -> Option<PointerButton> {
    match i32::from(button) {
        SDL_BUTTON_LEFT => Some(PointerButton::Primary),
        SDL_BUTTON_MIDDLE => Some(PointerButton::Middle),
        SDL_BUTTON_RIGHT => Some(PointerButton::Secondary),
        SDL_BUTTON_X1 => Some(PointerButton::Extra1),
        SDL_BUTTON_X2 => Some(PointerButton::Extra2),
        _ => None,
    }
}

fn named_key(keycode: SDL_Keycode) -> Option<Key> {
    match keycode {
        SDLK_ESCAPE => Some(Key::Escape),
        SDLK_BACKSPACE => Some(Key::Backspace),
        SDLK_DELETE => Some(Key::Delete),
        SDLK_TAB => Some(Key::Tab),
        SDLK_RETURN | SDLK_KP_ENTER => Some(Key::Enter),
        SDLK_HOME => Some(Key::Home),
        SDLK_END => Some(Key::End),
        SDLK_PAGEUP => Some(Key::PageUp),
        SDLK_PAGEDOWN => Some(Key::PageDown),
        SDLK_LEFT => Some(Key::ArrowLeft),
        SDLK_RIGHT => Some(Key::ArrowRight),
        SDLK_UP => Some(Key::ArrowUp),
        SDLK_DOWN => Some(Key::ArrowDown),
        SDLK_A => Some(Key::A),
        SDLK_C => Some(Key::C),
        SDLK_F => Some(Key::F),
        SDLK_V => Some(Key::V),
        SDLK_X => Some(Key::X),
        _ => None,
    }
}
