use crate::input::{Event, Key};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditOutcome {
    pub changed: bool,
    pub submitted: bool,
    pub cancelled: bool,
}

pub fn apply_events(text: &mut String, caret: &mut usize, events: &[Event]) -> EditOutcome {
    let mut outcome = EditOutcome::default();

    *caret = (*caret).min(text.chars().count());

    for event in events {
        match event {
            Event::Text(inserted) => {
                let at = byte_index(text, *caret);

                text.insert_str(at, inserted);
                *caret += inserted.chars().count();
                outcome.changed = true;
            }

            Event::Key {
                key, pressed: true, ..
            } => apply_key(text, caret, *key, &mut outcome),
            _ => {}
        }
    }

    outcome
}

fn apply_key(text: &mut String, caret: &mut usize, key: Key, outcome: &mut EditOutcome) {
    match key {
        Key::Backspace if *caret > 0 => {
            let start = byte_index(text, *caret - 1);
            let end = byte_index(text, *caret);

            text.replace_range(start..end, "");
            *caret -= 1;
            outcome.changed = true;
        }

        Key::Delete if *caret < text.chars().count() => {
            let start = byte_index(text, *caret);
            let end = byte_index(text, *caret + 1);

            text.replace_range(start..end, "");
            outcome.changed = true;
        }

        Key::ArrowLeft => *caret = caret.saturating_sub(1),
        Key::ArrowRight => *caret = (*caret + 1).min(text.chars().count()),
        Key::Home => *caret = 0,
        Key::End => *caret = text.chars().count(),
        Key::Enter => outcome.submitted = true,
        Key::Escape => outcome.cancelled = true,
        _ => {}
    }
}

fn byte_index(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(index, _)| index)
}
