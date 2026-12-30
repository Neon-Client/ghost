use neon_ui::{Event, Key, Modifiers, PointerButton};

use crate::ui::clipboard;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseState {
    Click,
    Released,
    Scroll,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MouseEvent {
    pub x: f32,
    pub y: f32,
    pub button: Option<Button>,
    pub state: MouseState,
    pub scroll: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum KeyEvent {
    Key { key: Key, modifiers: Modifiers },
    Char(char),
    Paste(String),
}

#[derive(Clone, Debug, Default)]
pub struct Input {
    pub mouse: [f32; 2],
    pub mouse_events: Vec<MouseEvent>,
    pub key_events: Vec<KeyEvent>,
}

impl MouseEvent {
    pub fn position(&self) -> [f32; 2] {
        [self.x, self.y]
    }

    pub fn is(&self, button: Button, state: MouseState) -> bool {
        self.button == Some(button) && self.state == state
    }

    pub fn clicked(&self, button: Button) -> bool {
        self.is(button, MouseState::Click)
    }

    pub fn released(&self, button: Button) -> bool {
        self.is(button, MouseState::Released)
    }
}

impl Input {
    pub fn collect(events: &[Event], previous_mouse: [f32; 2], scale: f32) -> Self {
        let mut input = Self {
            mouse: previous_mouse,
            ..Self::default()
        };

        for event in events {
            match event {
                Event::PointerMoved(position) => {
                    input.mouse = [position.x / scale, position.y / scale];
                }

                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                } => {
                    input.mouse = [pos.x / scale, pos.y / scale];

                    let button = match button {
                        PointerButton::Primary => Button::Left,
                        PointerButton::Secondary => Button::Right,
                        PointerButton::Middle => Button::Middle,
                        PointerButton::Extra1 | PointerButton::Extra2 => continue,
                    };

                    input.mouse_events.push(MouseEvent {
                        x: input.mouse[0],
                        y: input.mouse[1],
                        button: Some(button),
                        state: if *pressed {
                            MouseState::Click
                        } else {
                            MouseState::Released
                        },
                        scroll: 0.0,
                    });
                }

                Event::Scroll(delta) => input.mouse_events.push(MouseEvent {
                    x: input.mouse[0],
                    y: input.mouse[1],
                    button: None,
                    state: MouseState::Scroll,
                    scroll: delta.y,
                }),
                Event::PointerGone => input.mouse = [-1.0, -1.0],
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                } => input.key_events.push(KeyEvent::Key {
                    key: *key,
                    modifiers: *modifiers,
                }),
                Event::Text(text) => input.key_events.extend(text.chars().map(KeyEvent::Char)),
                Event::Paste(text) => input.key_events.push(KeyEvent::Paste(text.clone())),
                Event::Key { .. } | Event::WindowFocused(_) => {}
            }
        }

        if let Some(text) = clipboard::take_paste() {
            input.key_events.push(KeyEvent::Paste(text));
        }

        input
    }
}
