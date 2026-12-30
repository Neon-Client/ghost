mod description;
mod items;
mod number;
mod numeric;
mod range;
mod text;
mod toggle;

use crate::{
    feature::{Setting, Widget},
    menu::{
        color_picker::ColorEditor,
        context::{GuiContext, PopupId, Row, truncate_text},
        dropdown::Dropdown,
        property::{
            description::DescriptionBadge, items::ItemList, number::NumberState, range::RangeState,
            text::TextState, toggle::ToggleState,
        },
        style,
    },
    ui::{
        animation::{Animator, Ease},
        canvas::{Canvas, Text},
        font::FontFace,
        input::{Button, KeyEvent, MouseEvent, MouseState},
    },
};

pub struct PropertyItem {
    pub name: &'static str,
    pub vis: Animator,
    pub search_hidden: bool,
    description: DescriptionBadge,
    kind: PropertyKind,
}

enum PropertyKind {
    Toggle(ToggleState),
    Number(NumberState),
    Range(RangeState),
    Choice { dropdown: Dropdown },
    Multi { dropdown: Dropdown },
    Items { dropdown: Dropdown, list: ItemList },
    Color { editor: ColorEditor },
    Text(TextState),
}

impl PropertyItem {
    pub fn sort_order(&self) -> u8 {
        match self.kind {
            PropertyKind::Choice { .. }
            | PropertyKind::Multi { .. }
            | PropertyKind::Items { .. } => 0,
            PropertyKind::Text(_) => 1,
            PropertyKind::Number(_) | PropertyKind::Range(_) => 2,
            PropertyKind::Toggle(_) => 3,
            PropertyKind::Color { .. } => 4,
        }
    }

    pub fn from_setting(setting: &dyn Setting) -> Self {
        let kind = match setting.widget() {
            Widget::Toggle(toggle) => PropertyKind::Toggle(ToggleState::new(toggle)),
            Widget::Number(number) => PropertyKind::Number(NumberState::new(number)),
            Widget::Range(range) => PropertyKind::Range(RangeState::new(range)),
            Widget::Choice(_) => PropertyKind::Choice {
                dropdown: Dropdown::new(true),
            },
            Widget::Multi(_) => PropertyKind::Multi {
                dropdown: Dropdown::new(false),
            },
            Widget::Items(_) => PropertyKind::Items {
                dropdown: Dropdown::searchable(),
                list: ItemList::default(),
            },
            Widget::Color(picker) => PropertyKind::Color {
                editor: ColorEditor::new(picker.get()),
            },
            Widget::Text(text) => PropertyKind::Text(TextState::new(text)),
        };

        Self {
            name: setting.name(),
            vis: Animator::new(180.0, Ease::CubicOut),
            search_hidden: false,
            description: DescriptionBadge::new(),
            kind,
        }
    }

    pub fn is_focused(&self) -> bool {
        match &self.kind {
            PropertyKind::Number(state) => state.text_box.focused(),
            PropertyKind::Text(state) => state.text_box.focused(),
            PropertyKind::Range(state) => state.left_box.focused() || state.right_box.focused(),
            PropertyKind::Color { editor } => editor.is_focused(),
            PropertyKind::Items { dropdown, .. } => dropdown.is_searching(),
            _ => false,
        }
    }

    pub fn appeared(&mut self, setting: &dyn Setting) {
        match (&mut self.kind, setting.widget()) {
            (PropertyKind::Number(state), Widget::Number(number)) => state.reset(number),
            (PropertyKind::Range(state), Widget::Range(range)) => state.reset(range),

            (PropertyKind::Color { editor }, Widget::Color(picker)) => {
                editor.appeared(picker.get());
            }

            (PropertyKind::Text(state), Widget::Text(text)) => state.sync(text),
            _ => {}
        }
    }

    pub fn height(&self) -> f32 {
        match &self.kind {
            PropertyKind::Toggle(_) | PropertyKind::Color { .. } => 15.5,
            PropertyKind::Number(_) | PropertyKind::Range(_) => 21.0,
            PropertyKind::Choice { dropdown }
            | PropertyKind::Multi { dropdown }
            | PropertyKind::Items { dropdown, .. } => dropdown.height(),
            PropertyKind::Text(_) => 25.5,
        }
    }

    pub fn render(
        &mut self,
        canvas: &mut Canvas,
        ctx: &mut GuiContext,
        id: PopupId,
        setting: &dyn Setting,
        row: Row,
    ) {
        let description = setting.description().filter(|text| !text.is_empty());
        let row = Row {
            label_reserve: if description.is_some() {
                description::BADGE_RESERVE
            } else {
                0.0
            },
            ..row
        };

        let (label_width, label_offset) = match (&mut self.kind, setting.widget()) {
            (PropertyKind::Toggle(state), Widget::Toggle(toggle)) => {
                (toggle::render(canvas, ctx, toggle, row, state), 4.25)
            }

            (PropertyKind::Number(state), Widget::Number(number)) => {
                (number::render(canvas, ctx, number, row, state), 2.75)
            }

            (PropertyKind::Range(state), Widget::Range(range)) => {
                (range::render(canvas, ctx, range, row, state), 2.75)
            }

            (PropertyKind::Choice { dropdown }, Widget::Choice(select))
            | (PropertyKind::Multi { dropdown }, Widget::Multi(select)) => (
                dropdown.render(canvas, ctx, id, row, setting.name(), &select),
                1.5,
            ),

            (PropertyKind::Items { dropdown, list }, Widget::Items(selector)) => {
                list.refresh(selector, dropdown.query());

                let choices = list.choices(selector);

                (
                    dropdown.render(canvas, ctx, id, row, setting.name(), &choices),
                    1.5,
                )
            }

            (PropertyKind::Color { editor }, Widget::Color(picker)) => {
                let label_max_w = (row.width - 22.0 - row.label_reserve).max(0.0);
                let label =
                    truncate_text(canvas, setting.name(), FontFace::Medium, 7.0, label_max_w);
                let label_w = canvas.text_width(&label, FontFace::Medium, 7.0);

                canvas.text(
                    Text::new(&label, row.x, row.y + 4.25, 7.0)
                        .face(FontFace::Medium)
                        .color(style::text_primary(row.alpha)),
                );

                editor.render_button_row(canvas, ctx, id, row, picker.get(), &mut |color| {
                    picker.set(color)
                });

                (label_w, 4.25)
            }

            (PropertyKind::Text(state), Widget::Text(text)) => {
                (text::render(canvas, ctx, text, row, state), 1.5)
            }

            _ => return,
        };

        if let Some(description) = description {
            let row = Row {
                y: row.y + label_offset,
                ..row
            };

            self.description
                .render(canvas, ctx, description, row, label_width);
        }
    }

    pub fn on_mouse(
        &mut self,
        event: &MouseEvent,
        ctx: &mut GuiContext,
        id: PopupId,
        setting: &dyn Setting,
    ) -> bool {
        match (&mut self.kind, setting.widget()) {
            (PropertyKind::Toggle(state), Widget::Toggle(toggle)) => {
                if !event.clicked(Button::Left) || !state.hovered {
                    return false;
                }

                toggle.set(!toggle.get());

                true
            }

            (PropertyKind::Number(state), Widget::Number(number)) => {
                number::on_mouse(event, number, state)
            }

            (PropertyKind::Range(state), Widget::Range(range)) => {
                range::on_mouse(event, range, state)
            }

            (PropertyKind::Choice { dropdown }, Widget::Choice(_))
            | (PropertyKind::Multi { dropdown }, Widget::Multi(_))
            | (PropertyKind::Items { dropdown, .. }, Widget::Items(_)) => {
                dropdown.on_mouse(event, ctx, id)
            }

            (PropertyKind::Color { editor }, Widget::Color(picker)) => {
                editor.on_button_mouse(event, ctx, id, picker.get())
            }

            _ => false,
        }
    }

    pub fn on_stateless_mouse(&mut self, event: &MouseEvent) {
        match &mut self.kind {
            PropertyKind::Number(state) => {
                if event.released(Button::Left) {
                    state.dragging = false;
                }
            }

            PropertyKind::Range(state) => {
                if event.released(Button::Left) {
                    state.dragging_left = false;
                    state.dragging_right = false;
                }
            }

            PropertyKind::Text(state) => {
                if event.state == MouseState::Click
                    && let Some(button) = event.button
                {
                    state.text_box.clicked(button);
                }
            }

            _ => {}
        }
    }

    pub fn on_key(&mut self, event: &KeyEvent, setting: &dyn Setting) {
        match (&mut self.kind, setting.widget()) {
            (PropertyKind::Number(state), Widget::Number(number)) => {
                number::on_key(event, number, &mut state.text_box)
            }

            (PropertyKind::Range(state), Widget::Range(range)) => {
                range::on_key(event, range, state)
            }

            (PropertyKind::Text(state), Widget::Text(_)) => {
                text::on_key(event, &mut state.text_box)
            }

            _ => {}
        }
    }

    pub fn on_popup_mouse(
        &mut self,
        event: &MouseEvent,
        ctx: &mut GuiContext,
        setting: &dyn Setting,
    ) -> bool {
        match (&mut self.kind, setting.widget()) {
            (PropertyKind::Choice { dropdown }, Widget::Choice(select))
            | (PropertyKind::Multi { dropdown }, Widget::Multi(select)) => {
                dropdown.on_popup_mouse(event, ctx, &select)
            }

            (PropertyKind::Items { dropdown, list }, Widget::Items(selector)) => {
                dropdown.on_popup_mouse(event, ctx, &list.choices(selector))
            }

            (PropertyKind::Color { editor }, Widget::Color(picker)) => {
                editor.on_popup_mouse(event, ctx, picker.get(), &mut |color| picker.set(color))
            }

            _ => false,
        }
    }

    pub fn on_popup_key(&mut self, event: &KeyEvent, setting: &dyn Setting) -> bool {
        match (&mut self.kind, setting.widget()) {
            (PropertyKind::Color { editor }, Widget::Color(picker)) => {
                editor.on_popup_key(event, &mut |color| picker.set(color))
            }

            (PropertyKind::Items { dropdown, .. }, Widget::Items(_)) => dropdown.on_key(event),
            _ => false,
        }
    }

    pub fn close_popup(&mut self) {
        match &mut self.kind {
            PropertyKind::Choice { dropdown }
            | PropertyKind::Multi { dropdown }
            | PropertyKind::Items { dropdown, .. } => {
                dropdown.close();
            }

            PropertyKind::Color { editor } => editor.close(),
            _ => {}
        }
    }
}
