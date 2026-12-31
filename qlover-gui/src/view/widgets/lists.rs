//! Lists that drop down, whose items the user finds by typing.

use eframe::egui::{self, Key, Modifiers, RichText, Ui, vec2};

use super::{ROW, button_text_width, hide_frames, palette, set_label, soft_control};
use crate::type_ahead::TypeAhead;

/// Largest height of a list that drops down, which holds the keyboards to display without
/// scrolling.
const LIST_HEIGHT: f32 = 420.0;

/// Space that a list that drops down needs besides its items: its frame, and the gaps to its field
/// and to the edge of the window.
const LIST_GAP: f32 = 24.0;

/// Space at the sides of the text of an item.
const ITEM_PADDING: f32 = 8.0;

/// Widest field that a list drops down from.
pub(crate) const DROP_DOWN_WIDTH: f32 = 320.0;

/// Space between the name of a list and what is selected, in its field.
const NAME_GAP: f32 = 12.0;

/// Narrowest that a list drops down.
pub(in crate::view) const LIST_WIDTH: f32 = 128.0;

/// Returns the largest height of a list that drops down from a field at the cursor: that of the
/// larger space above or below the field, up to [`LIST_HEIGHT`].
fn list_height(ui: &Ui) -> f32 {
    let window = ui.ctx().content_rect();
    let top = ui.cursor().top();
    let room = (top - window.top()).max(window.bottom() - top - ROW);
    (room - LIST_GAP).clamp(ROW, LIST_HEIGHT)
}

/// Draws a list that drops down from what is selected, without a frame as those of the bar. It is
/// as wide as what is selected, up to the width of a combo box in the [`Ui`].
pub(in crate::view) fn drop_down(
    ui: &mut Ui,
    id: &str,
    selected: String,
    items: impl FnOnce(&mut Ui),
) -> egui::Response {
    drop_down_over(ui, id, selected, 1.0, items)
}

/// Draws a list as [`drop_down`] does, whose background has an opacity, so that what is below it
/// can be seen. What is selected shows in full under the pointer if it is cut.
pub(in crate::view) fn drop_down_over(
    ui: &mut Ui,
    id: &str,
    selected: String,
    opacity: f32,
    items: impl FnOnce(&mut Ui),
) -> egui::Response {
    let full = drop_down_width(ui, &selected);
    show_list(
        ui,
        id,
        (selected.clone().into(), full),
        selected,
        opacity,
        items,
    )
}

/// Draws a list as [`drop_down`] does, whose field starts with its name, so that a click on either
/// opens it. What is selected starts after a width at least, which aligns it with that of others.
/// The name is where the text of a label would be.
pub(in crate::view) fn named_drop_down(
    ui: &mut Ui,
    name: &str,
    name_width: f32,
    selected: String,
    items: impl FnOnce(&mut Ui),
) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let own = button_text_width(ui, name);
    let mut text = egui::text::LayoutJob::default();
    let weak = palette(ui).weak;
    text.append(name, 0.0, egui::TextFormat::simple(font.clone(), weak));
    let color = egui::Color32::PLACEHOLDER;
    let gap = name_width.max(own) - own + NAME_GAP;
    text.append(&selected, gap, egui::TextFormat::simple(font, color));
    let full = name_width.max(own) + NAME_GAP + drop_down_width(ui, &selected);
    let padding = ui.spacing().button_padding.x;
    let mut area = ui.available_rect_before_wrap();
    area.set_left(area.left() - padding);
    let row = egui::Layout::left_to_right(egui::Align::Center);
    // Its padding is beside the row, which would get wider if it held it.
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(row));
    child.spacing_mut().combo_width += name_width.max(own) + NAME_GAP;
    let field = show_list(&mut child, name, (text.into(), full), selected, 1.0, items);
    let mut taken = field.rect;
    taken.set_left(taken.left() + padding);
    ui.advance_cursor_after_rect(taken);
    set_label(ui, &field, name);
    field
}

/// Returns the width that a [`named_drop_down`] takes in a row that has the space.
pub(in crate::view) fn named_drop_down_width(ui: &Ui, name_width: f32, selected: &str) -> f32 {
    let selected = drop_down_width(ui, selected).min(ui.spacing().combo_width);
    name_width + NAME_GAP + selected - ui.spacing().button_padding.x
}

/// Draws the field of a list, with its text and the width that shows all of it, and the list. What
/// is selected shows under the pointer if it is cut.
fn show_list(
    ui: &mut Ui,
    id: &str,
    (text, full): (egui::WidgetText, f32),
    selected: String,
    opacity: f32,
    items: impl FnOnce(&mut Ui),
) -> egui::Response {
    let list = egui::style::StyleModifier::new(move |style: &mut egui::Style| {
        egui::containers::menu::menu_style(style);
        if opacity < 1.0 {
            let visuals = &mut style.visuals;
            visuals.window_fill = visuals.window_fill.gamma_multiply(opacity);
            // It would show through.
            visuals.popup_shadow = egui::Shadow::NONE;
        }
    });
    let field = ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(ui.spacing().combo_width));
        ui.spacing_mut().combo_width = 0.0;
        hide_frames(ui);
        soft_control(ui, false, |ui| {
            egui::ComboBox::from_id_salt(id)
                .selected_text(text)
                .truncate()
                .height(list_height(ui))
                .popup_style(list)
                .show_ui(ui, |ui| {
                    ui.set_min_width(LIST_WIDTH);
                    items(ui);
                })
                .response
        })
    });
    let field = field.inner;
    if full > field.rect.width() + 0.5 {
        field.on_hover_text(selected)
    } else {
        field
    }
}

/// Returns the width of a [`drop_down`] that shows what is selected in full.
pub(in crate::view) fn drop_down_width(ui: &Ui, selected: &str) -> f32 {
    let spacing = ui.spacing();
    let around = 2.0 * spacing.button_padding.x + spacing.icon_spacing + spacing.icon_width;
    button_text_width(ui, selected) + around
}

/// Returns whether the list that a [`Ui`] is for was just opened. It is to be asked once a pass.
fn just_opened(ui: &Ui) -> bool {
    // This pass only measures the list, and shows nothing.
    if ui.is_sizing_pass() {
        return false;
    }
    let id = ui.scope_id().with("shown");
    let now = ui.ctx().cumulative_pass_nr();
    let last = ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or(id, 0), now));
    last + 1 < now
}

/// Returns whether the keyboard focus came to an item from another one of its list.
///
/// [`egui::Response::gained_focus`] misses a focus that moved after the item was drawn.
pub(in crate::view) fn focus_came(ui: &Ui, list: egui::Id, item: &egui::Response) -> bool {
    let id = list.with("focus");
    item.has_focus()
        && ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or(id, egui::Id::NULL), item.id))
            != item.id
}

/// Items of a list that drops down, which the user finds by typing.
pub(in crate::view) struct Items {
    /// Whether the list was just opened.
    pub(in crate::view) opened: bool,
    /// Names of the items drawn so far.
    pub(in crate::view) names: Vec<String>,
    /// Widgets of the items drawn so far.
    pub(in crate::view) ids: Vec<egui::Id>,
    /// Item under the pointer.
    pub(in crate::view) hovered: Option<usize>,
    /// Item with the keyboard focus.
    pub(in crate::view) focused: Option<usize>,
}

impl Items {
    /// Draws an item, which gets the keyboard focus if it is the current one of a list just
    /// opened. Returns whether it was picked.
    pub(in crate::view) fn draw(
        &mut self,
        ui: &mut Ui,
        current: bool,
        name: impl Into<String>,
    ) -> bool {
        self.draw_noted(ui, current, name, None)
    }

    /// Draws an item as [`draw`](Self::draw) does, with a note in a weak color after its name.
    pub(in crate::view) fn draw_noted(
        &mut self,
        ui: &mut Ui,
        current: bool,
        name: impl Into<String>,
        note: Option<String>,
    ) -> bool {
        let name = name.into();
        let item = match note {
            Some(note) => {
                let note = RichText::new(note).color(palette(ui).weak);
                egui::Button::selectable(current, (name.as_str(), note))
            }
            None => egui::Button::selectable(current, name.as_str()),
        };
        let item = ui.add(item.min_size(vec2(ui.available_width(), ROW)));
        if item.hovered() {
            self.hovered = Some(self.ids.len());
        }
        if item.has_focus() {
            self.focused = Some(self.ids.len());
        }
        self.names.push(name);
        self.ids.push(item.id);
        if self.opened && current {
            item.request_focus();
            item.scroll_to_me(None);
        }
        if focus_came(ui, ui.scope_id(), &item) {
            item.scroll_to_me(None);
        }
        if item.clicked() {
            // Only a click of the mouse closes the list by itself.
            ui.close();
        }
        item.clicked()
    }
}

/// Draws the items of a list that drops down, as rows without gaps between them, and moves the
/// keyboard focus to what the user types.
pub(in crate::view) fn draw_items(ui: &mut Ui, draw: impl FnOnce(&mut Ui, &mut Items)) {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.spacing_mut().button_padding.x = ITEM_PADDING;
    let mut items = Items {
        opened: just_opened(ui),
        names: Vec::new(),
        ids: Vec::new(),
        hovered: None,
        focused: None,
    };
    if ui.is_sizing_pass() {
        draw(ui, &mut items);
        return;
    }
    let id = ui.scope_id().with("type-ahead");
    let mut search = if items.opened {
        TypeAhead::default()
    } else {
        ui.data(|d| d.get_temp::<TypeAhead>(id)).unwrap_or_default()
    };
    let now = ui.input(|i| i.time);
    if search.is_active(now) {
        // It is a part of the name, and would pick the item with the focus.
        ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space));
    }
    draw(ui, &mut items);
    let texts = ui.input(|i| {
        let texts = i.events.iter().filter_map(|e| match e {
            egui::Event::Text(text) => Some(text.clone()),
            _ => None,
        });
        texts.collect::<Vec<_>>()
    });
    let focus = ui.memory(|m| m.focused());
    let mut current = items.ids.iter().position(|&id| Some(id) == focus);
    for text in texts {
        if let Some(found) = search.find(&items.names, current, &text, now) {
            ui.memory_mut(|m| m.request_focus(items.ids[found]));
            current = Some(found);
        }
    }
    ui.data_mut(|d| d.insert_temp(id, search));
}
