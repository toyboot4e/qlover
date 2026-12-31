//! Widgets and shapes that all of the window shares.

use eframe::egui::{
    self, Align, Color32, Frame, Id, Key, KeyboardShortcut, Layout, Margin, Modifiers, RichText,
    ScrollArea, Sense, TextEdit, Ui, pos2,
    scroll_area::{ScrollBarVisibility, ScrollSource},
    text::CCursorRange,
    vec2,
};
use qlover::config::{DEFAULT_PROFILE, SystemSource};

use crate::{app::App, theme::Palette, type_ahead::TypeAhead};

/// Height of a row, on which labels center. The buttons next to them exceed the default one.
pub(super) const ROW: f32 = 28.0;

/// Widest a key of the board gets.
pub(super) const MAX_KEY: f32 = 46.0;

/// Space above and below the row of the bar.
pub(super) const BAR_MARGIN: f32 = 8.0;

/// Space around the heading of a group of settings.
const GROUP_GAP: f32 = 8.0;

/// Largest height of a list that drops down, which holds the keyboards to display without
/// scrolling.
const LIST_HEIGHT: f32 = 420.0;

/// Space that a list that drops down needs besides its items: its frame, and the gaps to its field
/// and to the edge of the window.
const LIST_GAP: f32 = 24.0;

/// Space between the rows of settings, which are close to each other as they are one list.
pub(super) const DENSE_GAP: f32 = 2.0;

/// Widest field that a list drops down from.
pub(crate) const DROP_DOWN_WIDTH: f32 = 320.0;

/// Opacity of the color behind a control without a frame under the pointer.
const SOFT_HOVER: f32 = 0.08;

/// Opacity of the color behind such a control that is open.
const SOFT_OPEN: f32 = 0.2;

/// Rounding of the color behind such a control.
const SOFT_CORNER: u8 = 8;

/// Narrowest that a list drops down.
pub(super) const LIST_WIDTH: f32 = 128.0;

/// Widest that the text of a suggestion gets in its row, which leaves the rest to the outlines.
pub(super) const SUGGESTION_TEXT: f32 = 0.6;

/// Space between the rows of the dictionaries.
pub(super) const ROW_GAP: f32 = 2.0;

/// Width of a card below which the names of the tabs get smaller, to stay on one line.
pub(super) const NARROW_TABS: f32 = 410.0;

/// Widest padding at each side of the name of a tab.
const WIDEST_TAB_PADDING: f32 = 22.0;

/// Height of the line under the name of the open tab.
const TAB_LINE: f32 = 2.0;

/// Height of a tab, all of which can be clicked, and of the heading of a card, which can be next to
/// tabs.
const TAB_HEIGHT: f32 = 39.0;

/// Opacity of the color behind the name of a tab that is open or under the pointer. It is weaker
/// than in a button, as it fills more.
const TAB_FILL: f32 = 0.12;

/// Strength of the color of a tab under the pointer, next to that of the open one.
const TAB_HOVER: f32 = 0.6;

/// Seconds that the name of a tab takes to light up or go dark.
pub(super) const TAB_FADE: f32 = 0.12;

/// Shortcut of the settings, as applications for macOS have it.
pub(super) const SETTINGS_SHORTCUT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma);

/// Shortcut that switches between columns and rows.
pub(super) const LAYOUT_SHORTCUT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::Slash);

/// Width of a dialog that asks for a confirmation.
const CONFIRM_WIDTH: f32 = 360.0;

/// Returns the colors of the theme in use.
pub(super) fn palette(ui: &Ui) -> Palette {
    Palette::of(ui.visuals())
}

/// Space between the edge of a card and its contents.
pub(super) const CARD_MARGIN: f32 = 14.0;

/// Width of the outline of a card, which is outside of its margin.
pub(super) const CARD_OUTLINE: f32 = 1.0;

/// Space beside a choice or a checkbox that has its color.
const CHOICE_MARGIN: f32 = 3.0;

/// Radius of the corners of that color.
const CHOICE_CORNER: f32 = 6.0;

/// Radius of the corners of a card.
const CARD_CORNER: u8 = 12;

/// Shape of the shadow of a card, whose color is in the [`Palette`].
const CARD_SHADOW: egui::Shadow = egui::Shadow {
    offset: [0, 3],
    blur: 14,
    spread: 0,
    color: egui::Color32::TRANSPARENT,
};

/// Returns the title of a card as it shows.
pub(super) fn card_title(ui: &Ui, title: &str) -> RichText {
    RichText::new(title).size(17.0).color(palette(ui).accent)
}

/// Draws a card.
pub(super) fn card<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    card_with_margin(ui, CARD_MARGIN, contents)
}

/// Draws a card with another margin.
pub(super) fn card_with_margin<R>(
    ui: &mut Ui,
    margin: f32,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let colors = palette(ui);
    // What scrolls is clipped at the sides of the card.
    let clip = ui.clip_rect().expand2(vec2(CARD_MARGIN, 0.0));
    let painter = ui.painter().with_clip_rect(clip);
    let below = painter.add(egui::Shape::Noop);
    let card = Frame::new()
        .fill(colors.card)
        .stroke((CARD_OUTLINE, colors.card_edge))
        .corner_radius(CARD_CORNER)
        .inner_margin(Margin::same(margin as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        });
    let shadow = egui::Shadow {
        color: colors.shadow,
        ..CARD_SHADOW
    };
    painter.set(below, shadow.as_shape(card.response.rect, CARD_CORNER));
    card.inner
}

/// Name of the area of the button that the card of the settings hangs from.
const CARD_TAB: &str = "card tab";

/// Paints `behind` a button what makes it a part of the card below, into which the area goes.
pub(super) fn paint_card_tab(ui: &Ui, behind: egui::layers::ShapeIdx, area: egui::Rect) {
    let colors = palette(ui);
    let corner = egui::CornerRadius {
        nw: CARD_CORNER,
        ne: CARD_CORNER,
        sw: 0,
        se: 0,
    };
    let outline = (CARD_OUTLINE, colors.card_edge);
    let inside = egui::StrokeKind::Inside;
    ui.painter().set(
        behind,
        egui::epaint::RectShape::new(area, corner, colors.card, outline, inside),
    );
    ui.data_mut(|d| d.insert_temp(Id::unique(CARD_TAB), area));
}

/// Opens the top of a card, whose right end is that of its tab, to that tab.
pub(super) fn join_card_tab(ui: &Ui, card: egui::Rect) {
    let Some(tab) = ui.data(|d| d.get_temp::<egui::Rect>(Id::unique(CARD_TAB))) else {
        return;
    };
    let colors = palette(ui);
    let painter = ui.painter();
    // The tab goes on over the outline of the card, and over its round corner at the right.
    let below = egui::Rect::from_x_y_ranges(
        tab.x_range(),
        card.top() - CARD_OUTLINE..=card.top() + CARD_OUTLINE,
    );
    let inside = below.shrink2(vec2(CARD_OUTLINE, 0.0));
    painter.rect_filled(inside, 0.0, colors.card);
    let corner = f32::from(CARD_CORNER);
    let corner = egui::Rect::from_min_max(
        card.right_top() - vec2(corner, 0.0),
        card.right_top() + vec2(0.0, corner),
    );
    painter.rect_filled(corner, 0.0, colors.card);
    let edge = card.right() - CARD_OUTLINE / 2.0;
    painter.vline(
        edge,
        card.top() - CARD_OUTLINE..=corner.bottom(),
        (CARD_OUTLINE, colors.card_edge),
    );
}

/// Draws the heading of a card, with the same line below as a row of tabs.
pub(super) fn draw_heading(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let mut inside = ui.available_rect_before_wrap();
    let top = inside.top() - CARD_MARGIN;
    inside.set_bottom(top + TAB_HEIGHT);
    let layout = Layout::left_to_right(Align::Center);
    let area = egui::UiBuilder::new().max_rect(inside.with_min_y(top));
    contents(&mut ui.new_child(area.layout(layout)));
    // The area itself would widen the card.
    ui.allocate_rect(inside, Sense::hover());
    draw_card_line(ui, inside);
}

/// Draws a line from edge to edge of a card, below an area between its margins.
pub(super) fn draw_card_line(ui: &Ui, area: egui::Rect) {
    let line = area.x_range().expand(CARD_MARGIN);
    // What scrolls in a card is clipped at its margins.
    let clip = ui.clip_rect().expand2(vec2(CARD_MARGIN, 0.0));
    ui.painter()
        .with_clip_rect(clip)
        .hline(line, area.bottom(), (1.0, palette(ui).border));
}

/// Returns an area of a height as wide as a card, which its contents do not widen.
///
/// A long text would otherwise, if only by a rounding error.
pub(super) fn fixed_area(ui: &mut Ui, height: f32) -> Ui {
    let size = vec2(ui.available_width(), height);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.new_child(egui::UiBuilder::new().max_rect(area))
}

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
            // Those drawn before this one follow.
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(id, shared));
        shared.offset
    }
}

/// Text on one line that scrolls sideways if it is too long.
pub(super) struct LongText {
    /// Identity among the texts that scroll, by which each keeps its place.
    pub(super) id: Id,
    /// Text.
    pub(super) text: egui::WidgetText,
    /// Widest that it gets.
    pub(super) width: f32,
    /// Whether its end shows first instead of its start.
    pub(super) from_end: bool,
    /// Whether the user can select it, which takes clicks and drags from what is below.
    pub(super) selectable: bool,
    /// Name of the texts that it scrolls together with, if any.
    pub(super) group: Option<&'static str>,
    /// What shows under the pointer instead of the text in full, if any.
    pub(super) hint: Option<String>,
}

impl LongText {
    /// Creates a text as wide as what is left of a [`Ui`].
    pub(super) fn new(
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
    pub(super) fn show(self, ui: &mut Ui) -> egui::Response {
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
fn long_field(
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

/// Draws a [`long_field`] with the frame of a text field.
pub(super) fn framed_field(
    ui: &mut Ui,
    id: &str,
    edit: TextEdit<'_>,
    margin: Margin,
    width: f32,
) -> egui::Response {
    let background = ui.painter().add(egui::Shape::Noop);
    let response = long_field(ui, id, edit, margin, width);
    let visuals = ui.visuals();
    let style = visuals.widgets.style(&response);
    let stroke = if response.has_focus() {
        focus_stroke(ui)
    } else {
        style.bg_stroke
    };
    let (rect, radius) = (response.rect, style.corner_radius);
    let fill = visuals.text_edit_bg_color();
    ui.painter()
        .set(background, egui::Shape::rect_filled(rect, radius, fill));
    ui.painter()
        .rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    response
}

/// Returns the largest height of a list that drops down from a field at the cursor: that of the
/// larger space above or below the field, up to [`LIST_HEIGHT`].
fn list_height(ui: &Ui) -> f32 {
    let window = ui.ctx().content_rect();
    let top = ui.cursor().top();
    let room = (top - window.top()).max(window.bottom() - top - ROW);
    (room - LIST_GAP).clamp(ROW, LIST_HEIGHT)
}

/// Takes away the frames of the controls, which then show by [`soft_control`].
pub(super) fn hide_frames(ui: &mut Ui) {
    let widgets = &mut ui.visuals_mut().widgets;
    for widget in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.weak_bg_fill = egui::Color32::TRANSPARENT;
        widget.bg_fill = egui::Color32::TRANSPARENT;
        widget.bg_stroke = egui::Stroke::NONE;
    }
}

/// Draws a control without a frame, which has a soft color behind it while it is open or under the
/// pointer.
pub(super) fn soft_control(
    ui: &mut Ui,
    open: bool,
    draw: impl FnOnce(&mut Ui) -> egui::Response,
) -> egui::Response {
    let behind = ui.painter().add(egui::Shape::Noop);
    let control = draw(ui);
    let colors = palette(ui);
    let fade = |what, on| {
        let id = control.id.with(what);
        ui.ctx().animate_bool_with_time(id, on, TAB_FADE)
    };
    let hovered = colors
        .text
        .gamma_multiply(SOFT_HOVER * fade("hover", control.hovered()));
    let fill = hovered.lerp_to_gamma(colors.accent.gamma_multiply(SOFT_OPEN), fade("open", open));
    let painter = ui.painter();
    painter.set(
        behind,
        egui::Shape::rect_filled(control.rect, SOFT_CORNER, fill),
    );
    if control.has_focus() {
        let inside = egui::StrokeKind::Inside;
        painter.rect_stroke(control.rect, SOFT_CORNER, focus_stroke(ui), inside);
    }
    control
}

/// Draws a list that drops down from what is selected, without a frame as those of the bar. It is
/// as wide as what is selected, up to the width of a combo box in the [`Ui`].
pub(super) fn drop_down(
    ui: &mut Ui,
    id: &str,
    selected: String,
    items: impl FnOnce(&mut Ui),
) -> egui::Response {
    drop_down_over(ui, id, selected, 1.0, items)
}

/// Draws a list as [`drop_down`] does, whose background has an opacity, so that what is below it
/// can be seen. What is selected shows in full under the pointer if it is cut.
pub(super) fn drop_down_over(
    ui: &mut Ui,
    id: &str,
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
    let full = drop_down_width(ui, &selected);
    let field = ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(ui.spacing().combo_width));
        ui.spacing_mut().combo_width = 0.0;
        hide_frames(ui);
        soft_control(ui, false, |ui| {
            egui::ComboBox::from_id_salt(id)
                .selected_text(selected.clone())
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
pub(super) fn drop_down_width(ui: &Ui, selected: &str) -> f32 {
    let spacing = ui.spacing();
    let around = 2.0 * spacing.button_padding.x + spacing.icon_spacing + spacing.icon_width;
    button_text_width(ui, selected) + around
}

/// Returns the width of the text of a button on one line.
pub(super) fn button_text_width(ui: &Ui, text: &str) -> f32 {
    let wrap = Some(egui::TextWrapMode::Extend);
    let text = egui::WidgetText::from(text);
    let text = text.into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Button);
    text.size().x
}

/// Draws a checkbox that is alone in its row, all of which can be clicked and lights up.
pub(super) fn check_row(ui: &mut Ui, on: &mut bool, label: &str) -> egui::Response {
    let behind = ui.painter().add(egui::Shape::Noop);
    let check = ui.checkbox(on, label);
    fill_row(ui, behind, &check, false);
    check
}

/// Draws a title that opens and closes what is below it, all of whose row can be clicked and lights
/// up. Returns what `body` does if it is open.
pub(super) fn collapsing_row<R>(
    ui: &mut Ui,
    id: impl egui::AsIdSalt,
    title: String,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let behind = ui.painter().add(egui::Shape::Noop);
    let list = ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = ROW;
        egui::CollapsingHeader::new(title)
            .id_salt(id)
            .show(ui, body)
    });
    let list = list.inner;
    fill_row(ui, behind, &list.header_response, false);
    list.body_returned
}

/// Draws one of a few choices in its row below their label, all of which can be clicked. It has the
/// color of what is open if it is `selected`, and lights up otherwise.
pub(super) fn choice_row(ui: &mut Ui, selected: bool, text: impl Into<String>) -> egui::Response {
    choice_row_with_space(ui, selected, text, 0.0)
}

/// Draws a [`choice_row`] with `space` between its mark and its text, for a symbol.
pub(super) fn choice_row_with_space(
    ui: &mut Ui,
    selected: bool,
    text: impl Into<String>,
    space: f32,
) -> egui::Response {
    let behind = ui.painter().add(egui::Shape::Noop);
    let choice = ui.horizontal(|ui| {
        ui.add_space(CARD_MARGIN);
        ui.add(Radio {
            space,
            ..Radio::new(selected, text)
        })
    });
    fill_row(ui, behind, &choice.inner, selected);
    choice.inner
}

/// Draws what is behind a row with a label and a field, which lights up under the pointer. Returns
/// the row, which is clicked outside of the field.
pub(super) fn light_row(ui: &Ui, id: Id) -> egui::Response {
    let area = ui.max_rect();
    let mut row = area.with_max_y(area.top() + ROW);
    row.set_left(row.left() - CHOICE_MARGIN);
    let whole = ui.interact(row, id, Sense::click());
    // It is only a larger area of its field, which takes the focus by itself.
    let hovered = whole.contains_pointer() && ui.is_enabled();
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), hovered, TAB_FADE);
    let color = palette(ui).hover.gamma_multiply(TAB_FILL * hover);
    ui.painter().rect_filled(row, CHOICE_CORNER, color);
    whole
}

/// Lets a control be clicked up to the end of its row, and sets the color `behind` it.
pub(super) fn fill_row(
    ui: &Ui,
    behind: egui::layers::ShapeIdx,
    control: &egui::Response,
    selected: bool,
) {
    let mut row = control.rect;
    row.set_right(ui.max_rect().right());
    row.set_left(row.left() - CHOICE_MARGIN);
    let whole = ui.interact(row, control.id, control.sense);
    let hover = ui.ctx().animate_bool_with_time(
        control.id.with("row"),
        whole.hovered() && ui.is_enabled(),
        TAB_FADE,
    );
    let colors = palette(ui);
    let color = if selected {
        colors.accent.gamma_multiply(TAB_FILL)
    } else {
        colors.hover.gamma_multiply(TAB_FILL * hover)
    };
    ui.painter()
        .set(behind, egui::Shape::rect_filled(row, CHOICE_CORNER, color));
}

/// Returns the area of the next row of a card, from edge to edge.
pub(super) fn next_row(ui: &Ui) -> egui::Rect {
    let top = ui.cursor().top();
    let sides = ui.max_rect().x_range().expand(CARD_MARGIN);
    egui::Rect::from_x_y_ranges(sides, top..=top + ROW)
}

/// Fills the next row of a card from edge to edge, as the open one of a list. It has the line of an
/// open tab on the right if what it opens is `beside` it.
pub(super) fn paint_shown_row(ui: &Ui, beside: bool) {
    let accent = palette(ui).accent;
    let row = next_row(ui);
    ui.painter()
        .rect_filled(row, 0.0, accent.gamma_multiply(TAB_FILL));
    if beside {
        let line = row.with_min_x(row.right() - TAB_LINE);
        ui.painter().rect_filled(line, 0.0, accent);
    }
}

/// Returns the outline of what has the keyboard focus.
pub(super) fn focus_stroke(ui: &Ui) -> egui::Stroke {
    egui::Stroke::new(1.0, palette(ui).focus)
}

/// Returns the margin of a text field as high as a button.
pub(super) fn field_margin(ui: &Ui) -> Margin {
    ui.spacing().button_padding.into()
}

/// Returns the name of a choice, which tells whether it is the default.
pub(crate) fn choice_name(name: String, is_default: bool) -> String {
    if is_default {
        format!("{name} (default)")
    } else {
        name
    }
}

/// Returns the name of a profile, with a note if qlover starts with it.
pub(super) fn profile_label(app: &App, name: &str) -> String {
    let is_default = app.session.config().profile_name(None) == name;
    // The note would only repeat this name.
    if is_default && name != DEFAULT_PROFILE {
        format!("{name} (default)")
    } else {
        name.to_owned()
    }
}

/// Returns the name of a system without that of its plugin.
pub(super) fn short_system(system: &SystemSource) -> String {
    let name = system.to_string();
    name.rsplit('/').next().unwrap_or_default().to_owned()
}

/// Returns the names of the profiles, each with that of its system unless it tells the system by
/// itself or all profiles have the same one.
pub(super) fn profile_systems(app: &App) -> Vec<(String, Option<String>)> {
    let config = app.session.config();
    let system = |name: &str| config.profile(name).map(|p| short_system(&p.system)).ok();
    let names = config.profile_names().into_iter();
    let mut profiles = names
        .map(|name| (name.to_owned(), system(name)))
        .collect::<Vec<_>>();
    let differ = profiles.iter().any(|(_, system)| *system != profiles[0].1);
    for (name, system) in &mut profiles {
        let tells = |system: &String| name.to_lowercase().contains(&system.to_lowercase());
        if !differ || system.as_ref().is_some_and(tells) {
            *system = None;
        }
    }
    profiles
}

/// Choice of one among others, with a mark that is filled if it is selected.
///
/// It is for choices that stay in sight. A list that drops down marks the selected item instead.
pub(super) struct Radio {
    /// Whether it is the one.
    pub(super) selected: bool,
    /// What it stands for, cut if it is too long.
    pub(super) text: String,
    /// What it reacts to.
    pub(super) sense: Sense,
    /// Identity, if it is not to depend on the place.
    pub(super) id: Option<Id>,
    /// Space for a symbol before the text.
    pub(super) space: f32,
}

impl Radio {
    /// Creates a choice that can be clicked.
    pub(super) fn new(selected: bool, text: impl Into<String>) -> Self {
        Self {
            selected,
            text: text.into(),
            sense: Sense::click(),
            id: None,
            space: 0.0,
        }
    }
}

impl egui::Widget for Radio {
    fn ui(self, ui: &mut Ui) -> egui::Response {
        let colors = palette(ui);
        let mark = ui.spacing().icon_width;
        let gap = ui.spacing().icon_spacing + self.space;
        // Among others in rows that wrap, it may go to the next one.
        let room = if ui.layout().main_wrap() {
            ui.max_rect().width()
        } else {
            ui.available_width()
        };
        let text = egui::WidgetText::from(self.text.as_str()).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (room - mark - gap).max(0.0),
            egui::TextStyle::Button,
        );
        let height = text.size().y.max(ui.spacing().interact_size.y);
        let (auto_id, area) = ui.allocate_space(vec2(mark + gap + text.size().x, height));
        let choice = ui.interact(area, self.id.unwrap_or(auto_id), self.sense);
        choice.widget_info(|| {
            let role = egui::accesskit::Role::RadioButton;
            egui::WidgetInfo::selected(role, ui.is_enabled(), self.selected, &self.text)
        });
        let hover = ui.ctx().animate_bool_with_time(
            choice.id.with("hover"),
            choice.hovered() || choice.has_focus(),
            TAB_FADE,
        );
        let center = pos2(area.left() + mark / 2.0, area.center().y);
        paint_mark(ui, center, self.selected, hover);
        let painter = ui.painter();
        let at = pos2(
            area.left() + mark + gap,
            area.center().y - text.size().y / 2.0,
        );
        let is_cut = text.elided;
        painter.galley(at, text, colors.text);
        if choice.has_focus() {
            let outside = egui::StrokeKind::Outside;
            painter.rect_stroke(
                area.expand2(vec2(CHOICE_MARGIN, 0.0)),
                CHOICE_CORNER,
                (1.0, colors.accent),
                outside,
            );
        }
        if is_cut {
            choice.on_hover_text(self.text)
        } else {
            choice
        }
    }
}

/// Paints the mark of a [`Radio`], given how far it is lit by the pointer.
fn paint_mark(ui: &Ui, center: egui::Pos2, selected: bool, hover: f32) {
    let colors = palette(ui);
    let size = ui.spacing().icon_width;
    let ring = if selected {
        colors.accent
    } else {
        colors.control_border.lerp_to_gamma(colors.hover, hover)
    };
    let painter = ui.painter();
    painter.circle_stroke(center, size / 2.0 - 1.0, (1.5, ring));
    if selected {
        painter.circle_filled(center, size / 4.0, colors.accent);
    }
}

/// Gives what can be clicked in a popup the frames that it has elsewhere, which egui leaves out as
/// in a menu.
pub(super) fn show_frames(ui: &mut Ui) {
    let widgets = ui.ctx().global_style().visuals.widgets.clone();
    ui.visuals_mut().widgets = widgets;
}

/// Returns the padding at each side of the name of a tab, given the width that the tabs have.
pub(super) fn tab_padding(width: f32) -> f32 {
    if width < NARROW_TABS {
        8.0
    } else {
        CARD_MARGIN
    }
}

/// Draws the names of tabs with a line below, `raise` above where the next row of a card would be.
///
/// The names have a padding to click on, and start at the edge of the card. The `count` of them
/// share the space that is left, up to a point.
pub(super) fn draw_tab_row(ui: &mut Ui, raise: f32, count: usize, names: impl FnOnce(&mut Ui)) {
    let mut inside = ui.available_rect_before_wrap();
    let least = tab_padding(inside.width());
    // As they were last drawn, which is infinite if they needed another line.
    let id = ui.next_auto_id().with("names");
    let share = |names: f32| {
        let share = (inside.width() + CARD_MARGIN - names) / (2.0 * count as f32);
        share.floor().clamp(least, WIDEST_TAB_PADDING.max(least))
    };
    let padding = ui.data(|d| d.get_temp::<f32>(id)).map_or(least, share);
    let mut area = inside.expand2(vec2(CARD_MARGIN, 0.0));
    area.set_top(inside.top() - raise);
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(area));
    row.spacing_mut().button_padding = vec2(padding, 0.0);
    row.spacing_mut().item_spacing = vec2(0.0, 0.0);
    row.spacing_mut().interact_size.y = TAB_HEIGHT;
    let left = row.cursor().left();
    let right = row.horizontal_wrapped(|ui| {
        names(ui);
        ui.cursor().left()
    });
    let drawn = if row.min_rect().height() > 1.5 * TAB_HEIGHT {
        f32::INFINITY
    } else {
        right.inner - left - 2.0 * padding * count as f32
    };
    ui.data_mut(|d| d.insert_temp(id, drawn));
    if share(drawn) != padding {
        ui.ctx()
            .request_discard("the tabs were laid out for other widths");
        ui.ctx().request_repaint();
    }
    inside.set_bottom(row.min_rect().bottom());
    // The area itself would widen the card.
    ui.allocate_rect(inside, Sense::hover());
    draw_card_line(ui, inside);
}

/// Draws the name of a tab as high as the row of its [`Ui`], which is filled and underlined if the
/// tab is open and lights up under the pointer. The `first` one is in the corner of the card.
pub(super) fn tab_name<'a>(
    ui: &mut Ui,
    open: bool,
    first: bool,
    text: impl egui::IntoAtoms<'a>,
) -> egui::Response {
    let colors = palette(ui);
    let id = ui.next_auto_id();
    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let fade = |what, on| ui.ctx().animate_bool_with_time(id.with(what), on, TAB_FADE);
    let (hover, shown) = (fade("hover", hovered), fade("open", open));
    let color = colors.weak.lerp_to_gamma(colors.text, hover.max(shown));
    let visuals = ui.visuals_mut();
    visuals.widgets.inactive.fg_stroke.color = color;
    visuals.widgets.hovered.fg_stroke.color = color;
    let behind = ui.painter().add(egui::Shape::Noop);
    let name = egui::Button::selectable(open, text)
        .min_size(vec2(0.0, ui.spacing().interact_size.y))
        .fill(Color32::TRANSPARENT)
        .stroke(egui::Stroke::NONE);
    let name = ui.add(name);
    let mut area = name.rect;
    let painter = ui.painter();
    // Between two pixels, the line would look thinner under some names than under others.
    let pixel = 1.0 / ui.pixels_per_point();
    area.set_bottom(painter.round_to_pixel_center(area.bottom()) - 0.5 * pixel);
    let rounding = egui::CornerRadius {
        nw: if first { CARD_CORNER - 1 } else { 0 },
        ..egui::CornerRadius::ZERO
    };
    let selected = colors.accent.gamma_multiply(TAB_FILL);
    let hovered_line = colors.hover.gamma_multiply(TAB_HOVER * hover);
    let hovered = hovered_line.gamma_multiply(TAB_FILL);
    let fill = hovered.lerp_to_gamma(selected, shown);
    painter.set(behind, egui::Shape::rect_filled(area, rounding, fill));
    let line = area.with_min_y(area.bottom() - TAB_LINE);
    painter.rect_filled(line, 0.0, hovered_line.lerp_to_gamma(colors.accent, shown));
    if name.has_focus() {
        let inside = egui::StrokeKind::Inside;
        painter.rect_stroke(area, rounding, focus_stroke(ui), inside);
    }
    name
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
pub(super) fn focus_came(ui: &Ui, list: egui::Id, item: &egui::Response) -> bool {
    let id = list.with("focus");
    item.has_focus()
        && ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or(id, egui::Id::NULL), item.id))
            != item.id
}

/// Items of a list that drops down, which the user finds by typing.
pub(super) struct Items {
    /// Whether the list was just opened.
    pub(super) opened: bool,
    /// Names of the items drawn so far.
    pub(super) names: Vec<String>,
    /// Widgets of the items drawn so far.
    pub(super) ids: Vec<egui::Id>,
    /// Item under the pointer.
    pub(super) hovered: Option<usize>,
    /// Item with the keyboard focus.
    pub(super) focused: Option<usize>,
}

impl Items {
    /// Draws an item, which gets the keyboard focus if it is the current one of a list just
    /// opened. Returns whether it was picked.
    pub(super) fn draw(&mut self, ui: &mut Ui, current: bool, name: impl Into<String>) -> bool {
        self.draw_noted(ui, current, name, None)
    }

    /// Draws an item as [`draw`](Self::draw) does, with a note in a weak color after its name.
    pub(super) fn draw_noted(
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
                ui.selectable_label(current, (name.as_str(), note))
            }
            None => ui.selectable_label(current, &name),
        };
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

/// Draws the items of a list that drops down, and moves the keyboard focus to what the user types.
pub(super) fn draw_items(ui: &mut Ui, draw: impl FnOnce(&mut Ui, &mut Items)) {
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

/// Returns whether the window looks as on macOS.
///
/// It asks egui instead of the compiler, so that tests and debug builds show it as on another
/// system.
pub(super) fn is_macos(ctx: &egui::Context) -> bool {
    ctx.os() == egui::os::OperatingSystem::Mac
}

/// Draws an error on as many lines as it needs, without the lines that quote a file.
pub(super) fn draw_error(ui: &mut Ui, error: &str) {
    let is_quote = |line: &&str| {
        let line = line
            .trim_start()
            .trim_start_matches(|c: char| c.is_ascii_digit());
        line.trim_start().starts_with('|')
    };
    let lines = error.lines().filter(|line| !is_quote(line));
    let text = lines.collect::<Vec<_>>().join("\n");
    // A column would justify it.
    ui.horizontal_wrapped(|ui| ui.colored_label(palette(ui).bad, text));
}

/// Names a widget for screen readers, which its text alone does not do.
pub(super) fn set_label(ui: &Ui, widget: &egui::Response, label: &str) {
    ui.ctx()
        .accesskit_node_builder(widget.id, |node| node.set_label(label));
}

/// Returns a number with what it counts, which adds an ending to a word for any number but one.
pub(super) fn counted(count: usize, word: &str, one: &str, many: &str) -> String {
    let end = if count == 1 { one } else { many };
    format!("{count} {word}{end}")
}

/// Returns a text with its first letter in upper case, for those that the TUI shows in lower case.
pub(crate) fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars.clone()).collect()
}

/// Draws the heading of a section of a card, which stands out from the settings under it.
pub(super) fn draw_section(ui: &mut Ui, title: &str) {
    ui.add_space(14.0);
    ui.label(section_title(ui, title));
    draw_section_line(ui);
}

/// Draws the line under the heading of a section, closer to it than other rows are.
pub(super) fn draw_section_line(ui: &mut Ui) {
    ui.add_space(-6.0);
    let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    draw_card_line(ui, space.with_max_y(space.center().y));
}

/// Draws the heading of a group of settings, with a note beside it that may be empty. The first
/// group has no space above it.
pub(super) fn draw_group(ui: &mut Ui, title: &str, note: &str) {
    let dense = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, GROUP_GAP);
    if ui.min_rect().height() > 1.0 {
        ui.add_space(14.0);
    }
    ui.scope(|ui| {
        // It is as high as its text, as the heading of `draw_section` is.
        ui.spacing_mut().interact_size.y = 0.0;
        ui.horizontal(|ui| {
            ui.label(section_title(ui, title));
            if !note.is_empty() {
                ui.weak(note);
            }
        });
    });
    draw_section_line(ui);
    ui.spacing_mut().item_spacing.y = dense;
}

/// Returns the heading of a section of a card as it shows.
pub(super) fn section_title(ui: &Ui, title: &str) -> RichText {
    RichText::new(title).size(15.0).color(palette(ui).accent)
}

/// Draws the buttons that end a dialog or a form, at its right with the one that acts last. Returns
/// whether that one was clicked, and whether the other one was.
pub(super) fn draw_answers(
    ui: &mut Ui,
    cancel: &str,
    act: impl FnOnce(&mut Ui) -> bool,
) -> (bool, bool) {
    let row = ui.horizontal(|ui| {
        from_right(ui, |ui| {
            let acts = act(ui);
            (acts, ui.button(cancel).clicked())
        })
    });
    row.inner
}

/// Asks in a dialog over the rest of the window whether to do what cannot be undone. Returns the
/// answer once there is one.
pub(super) fn confirm(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    act: &str,
    contents: impl FnOnce(&mut Ui),
) -> Option<bool> {
    let frame = Frame::window(&ctx.global_style());
    let modal = egui::Modal::new(Id::unique(id)).frame(frame);
    let modal = modal.show(ctx, |ui| {
        ui.set_width(CONFIRM_WIDTH);
        let closes = draw_window_heading(ui, |ui| {
            ui.add(egui::Label::new(card_title(ui, title)).truncate());
        });
        contents(ui);
        ui.label("This cannot be undone.");
        let (acts, cancels) = draw_answers(ui, "Cancel", |ui| {
            let act = RichText::new(act).color(palette(ui).bad);
            ui.button(act).clicked()
        });
        (acts, closes || cancels)
    });
    let (acts, cancels) = modal.inner;
    if acts {
        Some(true)
    } else {
        (cancels || modal.should_close()).then_some(false)
    }
}

/// Button that tells what it does under the pointer, or why it is disabled.
pub(super) struct ActionButton {
    /// What it shows.
    text: egui::WidgetText,
    /// Its name for accessibility, if that is not what it shows.
    label: Option<String>,
    /// What it does.
    hint: Option<egui::WidgetText>,
    /// Why it is disabled, if it is.
    disabled: Option<egui::WidgetText>,
}

impl ActionButton {
    /// Creates a button that is enabled.
    pub(super) fn new(text: impl Into<egui::WidgetText>) -> Self {
        Self {
            text: text.into(),
            label: None,
            hint: None,
            disabled: None,
        }
    }

    /// Names the button for accessibility.
    pub(super) fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Tells what the button does.
    pub(super) fn hint(mut self, hint: impl Into<egui::WidgetText>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Disables the button unless it is `possible`, and tells `why` it is not.
    pub(super) fn enabled(mut self, possible: bool, why: impl Into<egui::WidgetText>) -> Self {
        self.disabled = (!possible).then(|| why.into());
        self
    }

    /// Draws the button, and returns whether it was clicked.
    pub(super) fn clicked(self, ui: &mut Ui) -> bool {
        let mut button = ui.add_enabled(self.disabled.is_none(), egui::Button::new(self.text));
        if let Some(label) = self.label {
            set_label(ui, &button, &label);
        }
        if let Some(hint) = self.hint {
            button = button.on_hover_text(hint);
        }
        if let Some(why) = self.disabled {
            button = button.on_disabled_hover_text(why);
        }
        button.clicked()
    }
}

/// Draws the rest of a row from its right end.
pub(super) fn from_right<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_layout(Layout::right_to_left(Align::Center), contents)
        .inner
}

/// Draws the rest of a row with `end` at its right, which is drawn from there, and then `start` in
/// the space left. Returns what both do, with that of `start` first.
pub(super) fn split_row<A, B>(
    ui: &mut Ui,
    end: impl FnOnce(&mut Ui) -> B,
    start: impl FnOnce(&mut Ui) -> A,
) -> (A, B) {
    from_right(ui, |ui| {
        let end = end(ui);
        let start = ui.with_layout(Layout::left_to_right(Align::Center), start);
        (start.inner, end)
    })
}

/// Returns whether enter was pressed in a text field.
pub(super) fn entered(ui: &Ui, field: &egui::Response) -> bool {
    field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// Draws a link to a web page, which shows its address under the pointer.
///
/// It is underlined at all times, where egui does so only under the pointer.
pub(super) fn draw_link(ui: &mut Ui, text: impl Into<String>, page: &str) {
    let color = ui.visuals().hyperlink_color;
    let text = RichText::new(text).color(color).underline();
    ui.hyperlink_to(text, page).on_hover_text(page);
}

/// How the user answers a text field with a button.
pub(super) struct FieldAnswer {
    /// Whether the button was clicked.
    pub(super) button: bool,
    /// Whether enter was pressed in the field.
    pub(super) enter: bool,
}

/// Draws a text field, whose name shows under the pointer, with its buttons at the right. They are
/// drawn from the right, and tell whether the one that takes the text was clicked.
pub(super) fn draw_field_row(
    ui: &mut Ui,
    name: &str,
    edit: TextEdit<'_>,
    buttons: impl FnOnce(&mut Ui) -> bool,
) -> FieldAnswer {
    let row = ui.horizontal(|ui| {
        split_row(ui, buttons, |ui| {
            let (margin, width) = (field_margin(ui), ui.available_width());
            let field = framed_field(ui, name, edit, margin, width);
            set_label(ui, &field, name);
            let enter = entered(ui, &field);
            field.on_hover_text(name);
            enter
        })
    });
    let (enter, button) = row.inner;
    FieldAnswer { button, enter }
}

/// Gives a text field the keyboard focus with its text selected, so that typing replaces it.
pub(super) fn focus_field(ui: &Ui, field: &egui::Response, text: &str) {
    field.request_focus();
    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), field.id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::select_all_str(text)));
    state.store(ui.ctx(), field.id);
}

/// Draws the heading of a window as that of a card, and returns whether the user closes the window.
pub(super) fn draw_window_heading(ui: &mut Ui, title: impl FnOnce(&mut Ui)) -> bool {
    let mut closes = false;
    draw_heading(ui, |ui| {
        let close = ActionButton::new("×")
            .label("Close window")
            .hint("Close (Esc)");
        ((), closes) = split_row(ui, |ui| close.clicked(ui), title);
    });
    closes
}
