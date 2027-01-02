//! Text that scrolls if it is too long for its place.

use eframe::egui::{
    self, Align, Frame, Id, Layout, Margin, ScrollArea, Sense, TextEdit, Ui, pos2,
    scroll_area::{ScrollBarVisibility, ScrollSource},
    vec2,
};

/// Returns an area that scrolls sideways by the wheel or a trackpad, without a scroll bar.
fn sideways(id: Id) -> ScrollArea {
    ScrollArea::horizontal()
        .id_salt(id)
        .auto_shrink(false)
        .min_scrolled_width(0.0)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .scroll_source(ScrollSource::MOUSE_WHEEL)
}

/// Place of texts that scroll sideways together.
#[derive(Debug, Clone, Copy, Default)]
struct SharedScroll {
    /// How far they are scrolled from the side that shows first. Shorter ones stop at their end.
    offset: f32,
    /// How far the longest one goes.
    longest: f32,
    /// How far the longest one so far goes in this pass.
    longest_so_far: f32,
    /// Pass that drew them last.
    pass: u64,
}

impl SharedScroll {
    /// Follows the wheel over the place of a text, given how far that one goes, and returns how far
    /// the texts are scrolled.
    fn follow(ui: &Ui, id: Id, place: egui::Rect, length: f32, from_end: bool) -> f32 {
        let pass = ui.ctx().cumulative_pass_nr();
        let wheel = if ui.rect_contains_pointer(place) {
            ui.input(|i| i.smooth_scroll_delta().x)
        } else {
            0.0
        };
        let mut shared = ui.data(|d| d.get_temp::<Self>(id)).unwrap_or_default();
        if shared.pass != pass {
            shared.longest = shared.longest_so_far;
            shared.longest_so_far = 0.0;
            shared.pass = pass;
        }
        shared.longest_so_far = shared.longest_so_far.max(length);
        let by = if from_end { wheel } else { -wheel };
        let longest = shared.longest.max(length);
        let offset = (shared.offset + by).clamp(0.0, longest);
        if wheel != 0.0 && offset != shared.offset {
            shared.offset = offset;
            // The texts drawn before this one only follow in the next frame.
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(id, shared));
        shared.offset
    }
}

/// Text on one line that scrolls sideways if it is too long.
pub(in crate::view) struct LongText {
    /// Identity among the texts that scroll, by which each keeps its place.
    pub(in crate::view) id: Id,
    /// Text.
    pub(in crate::view) text: egui::WidgetText,
    /// Widest that it gets.
    pub(in crate::view) width: f32,
    /// Whether its end shows first instead of its start.
    pub(in crate::view) from_end: bool,
    /// Whether the user can select it, which takes clicks and drags from what is below.
    pub(in crate::view) selectable: bool,
    /// Name of the texts that it scrolls together with, if any.
    pub(in crate::view) group: Option<&'static str>,
    /// What shows under the pointer instead of the text in full, if any.
    pub(in crate::view) hint: Option<String>,
}

impl LongText {
    /// Creates a text as wide as what is left of a [`Ui`].
    pub(in crate::view) fn new(
        ui: &Ui,
        id: impl std::hash::Hash + std::fmt::Debug,
        text: impl Into<egui::WidgetText>,
    ) -> Self {
        Self {
            id: Id::unique(("long text", id)),
            text: text.into(),
            width: ui.available_width(),
            from_end: false,
            selectable: true,
            group: None,
            hint: None,
        }
    }

    /// Draws the text, which shows in full under the pointer if it is too long and has no hint.
    pub(in crate::view) fn show(self, ui: &mut Ui) -> egui::Response {
        let full = self.text.text().to_owned();
        let wrap = Some(egui::TextWrapMode::Extend);
        let galley = self
            .text
            .into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Body);
        let size = galley.size();
        let label = egui::Label::new(galley).selectable(self.selectable);
        let width = self.width.max(0.0);
        let length = (size.x - width).max(0.0);
        let follow = |ui: &Ui, place: egui::Rect| {
            let id = Id::unique(("long texts", self.group?));
            Some(SharedScroll::follow(ui, id, place, length, self.from_end))
        };
        if length == 0.0 {
            let shown = ui.add(label);
            let rect = shown.rect;
            let left = if self.from_end {
                rect.right() - width
            } else {
                rect.left()
            };
            let place = egui::Rect::from_min_size(pos2(left, rect.top()), vec2(width, size.y));
            follow(ui, place);
            return match self.hint {
                Some(hint) => shown.on_hover_text(hint),
                None => shown,
            };
        }
        let size = vec2(width, size.y);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let layout = Layout::top_down(Align::Min);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(layout));
        let scroll = match follow(ui, area) {
            Some(offset) => {
                let offset = offset.min(length);
                let offset = if self.from_end {
                    length - offset
                } else {
                    offset
                };
                sideways(self.id)
                    .scroll_source(ScrollSource::NONE)
                    .horizontal_scroll_offset(offset)
            }
            None => sideways(self.id).stick_to_right(self.from_end),
        };
        scroll
            .show(&mut child, |ui| ui.add(label.extend()))
            .inner
            .on_hover_text(self.hint.unwrap_or(full))
    }
}

/// Draws a text field of a width without a frame, which scrolls sideways if its text is too long.
pub(super) fn long_field(
    ui: &mut Ui,
    id: &str,
    edit: TextEdit<'_>,
    margin: Margin,
    width: f32,
) -> egui::Response {
    ui.scope(|ui| {
        ui.set_max_width(width);
        let area = sideways(Id::unique(("long field", id)))
            .auto_shrink([false, true])
            .animated(false);
        let shown = area.show(ui, |ui| {
            let edit = edit.frame(Frame::new().inner_margin(margin));
            ui.add(edit.clip_text(false).desired_width(width))
        });
        let rect = shown.inner_rect.with_max_y(shown.inner.rect.bottom());
        shown.inner.with_new_rect(rect)
    })
    .inner
}
