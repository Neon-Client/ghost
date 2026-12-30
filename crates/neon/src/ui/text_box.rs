use neon_ui::{Key, Modifiers};

use crate::ui::{clipboard, input::Button};

#[derive(Clone, Debug, Default)]
pub struct TextBox {
    text: Vec<char>,
    hovered: bool,
    focused: bool,
    caret: usize,
    selection: Option<(usize, usize)>,
}

impl TextBox {
    pub fn update(&mut self, mouse: [f32; 2], x: f32, y: f32, width: f32, height: f32) {
        self.hovered = hovering(mouse, x, y, width, height);
    }

    pub fn hovered(&self) -> bool {
        self.hovered
    }

    pub fn focused(&self) -> bool {
        self.focused
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn set_caret(&mut self, caret: usize) {
        self.caret = caret.min(self.text.len());
    }

    pub fn clicked(&mut self, button: Button) -> bool {
        if self.hovered && button == Button::Left {
            self.focused = true;
            true
        } else if button == Button::Left && self.focused {
            self.focused = false;
            true
        } else {
            false
        }
    }

    pub fn key_pressed(&mut self, key: Key, modifiers: Modifiers) -> bool {
        if !self.focused {
            return false;
        }

        let ctrl = modifiers.ctrl;
        let shift = modifiers.shift;

        match key {
            Key::Backspace => {
                if self.has_selection() {
                    self.delete_selection();
                } else if ctrl {
                    let start = self.previous_word(self.caret);

                    if start < self.caret {
                        self.text.drain(start..self.caret);
                        self.caret = start;
                    }
                } else if self.caret > 0 {
                    self.text.remove(self.caret - 1);
                    self.caret -= 1;
                }

                self.selection = None;
                true
            }

            Key::Delete => {
                if self.has_selection() {
                    self.delete_selection();
                } else if ctrl {
                    let next = self.next_word(self.caret);

                    self.text.drain(self.caret..next);
                } else if self.caret < self.text.len() {
                    self.text.remove(self.caret);
                }

                self.selection = None;
                true
            }

            Key::ArrowLeft => {
                let target = if ctrl {
                    self.previous_word(self.caret)
                } else {
                    self.caret.saturating_sub(1)
                };

                self.move_caret(target, shift);
                true
            }

            Key::ArrowRight => {
                let target = if ctrl {
                    self.next_word(self.caret)
                } else {
                    (self.caret + 1).min(self.text.len())
                };

                self.move_caret(target, shift);
                true
            }

            Key::A if ctrl => {
                self.selection = Some((0, self.text.len()));
                self.caret = self.text.len();
                true
            }

            Key::C if ctrl && self.has_selection() => {
                clipboard::copy(self.selected_text());
                true
            }

            Key::X if ctrl && self.has_selection() => {
                clipboard::copy(self.selected_text());
                self.delete_selection();
                true
            }

            Key::V if ctrl => {
                clipboard::request_paste();
                true
            }

            Key::Escape | Key::Enter => {
                self.focused = false;
                true
            }

            _ => false,
        }
    }

    pub fn char_typed(&mut self, character: char) -> bool {
        if !self.focused || character.is_control() {
            return false;
        }

        if self.has_selection() {
            self.delete_selection();
        }

        self.text.insert(self.caret, character);
        self.caret += 1;
        self.selection = None;

        true
    }

    pub fn paste(&mut self, text: &str) -> bool {
        if !self.focused || text.is_empty() {
            return false;
        }

        if self.has_selection() {
            self.delete_selection();
        }

        let characters: Vec<char> = text
            .chars()
            .filter(|character| !character.is_control())
            .collect();

        self.text
            .splice(self.caret..self.caret, characters.iter().copied());
        self.caret += characters.len();
        self.selection = None;

        true
    }

    pub fn value(&self) -> String {
        self.text.iter().collect()
    }

    pub fn set_value(&mut self, text: &str) {
        self.text = text.chars().collect();
        self.caret = self.caret.min(self.text.len());
        self.selection = None;
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn prefix(&self, length: usize) -> String {
        self.text[..length.min(self.text.len())].iter().collect()
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.caret = 0;
        self.selection = None;
    }

    pub fn selection_range(&self) -> Option<(usize, usize)> {
        self.selection
            .filter(|(start, end)| start != end)
            .map(|(start, end)| (start.min(end), start.max(end)))
    }

    pub fn selected_text(&self) -> String {
        self.selection_range()
            .map(|(start, end)| self.text[start..end].iter().collect())
            .unwrap_or_default()
    }

    fn has_selection(&self) -> bool {
        self.selection_range().is_some()
    }

    fn move_caret(&mut self, target: usize, shift: bool) {
        if shift {
            let start = match self.selection {
                Some((start, end)) if start != end => start,
                _ => self.caret,
            };

            self.selection = Some((start, target));
        } else {
            self.selection = None;
        }

        self.caret = target;
    }

    fn delete_selection(&mut self) {
        if let Some((start, end)) = self.selection_range() {
            self.text.drain(start..end);
            self.caret = start;
        }

        self.selection = None;
    }

    fn previous_word(&self, position: usize) -> usize {
        if position == 0 {
            return 0;
        }

        let mut index = position - 1;

        while index > 0 && !self.text[index].is_alphanumeric() {
            index -= 1;
        }

        while index > 0 && self.text[index - 1].is_alphanumeric() {
            index -= 1;
        }

        index
    }

    fn next_word(&self, position: usize) -> usize {
        let mut index = position;

        while index < self.text.len() && self.text[index].is_alphanumeric() {
            index += 1;
        }

        while index < self.text.len() && !self.text[index].is_alphanumeric() {
            index += 1;
        }

        index
    }
}

pub fn hovering(mouse: [f32; 2], x: f32, y: f32, width: f32, height: f32) -> bool {
    mouse[0] >= x && mouse[0] <= x + width && mouse[1] >= y && mouse[1] <= y + height
}
