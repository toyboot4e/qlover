//! Drawing of the GUI.

use std::{path::Path, sync::Arc};

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Id, Key, KeyboardShortcut, Layout, Margin,
    Modifiers, RichText, ScrollArea, Sense, TextEdit, Ui,
    containers::menu::{MenuButton, MenuConfig},
    pos2,
    scroll_area::{ScrollBarVisibility, ScrollSource},
    text::{CCursorRange, LayoutJob, TextFormat},
    vec2,
};
use qlover::{
    EngineRequest, EntryField,
    config::{
        Args, ConfigError, DEFAULT_PLUGIN, DEFAULT_PLUGIN_URL, DEFAULT_PROFILE, DictionarySource,
        PluginsDir, Setting, SpacePlacement, SystemSource,
        app::{AppSetting, Appearance},
        plugin::Plugin,
    },
    input::{self, DeviceRow, DeviceStatus, Health, Machine, chord::ChordMode},
    model::{
        board::{BoardShape, KEY, Place, key_places},
        entries::{EntryFilter, FoundEntry},
        keymap::DeviceKeys,
        keys::LetterWithSide,
        suggestions::Suggestion,
    },
    session::{EntryError, SystemKeymaps},
};

use crate::{
    app::{
        App, DictionaryAction, EMPTY, EditedEntry, Entry, GitMissing, InstallFailure, LogTab,
        NamedProfile, ProfileToName, SettingsPage, Window,
    },
    theme::Palette,
    type_ahead::TypeAhead,
};

/// Height of a row, on which labels center. The buttons next to them exceed the default one.
const ROW: f32 = 28.0;

/// Widest a key of the board gets.
const MAX_KEY: f32 = 46.0;

/// Narrowest window with the board next to the strokes.
const WIDE: f32 = 752.0;

/// Space that the connection has at least in a wide bar, which cuts longer ones.
const STATUS_WIDTH: f32 = 130.0;

/// Width of the dot that stands for the connection.
const DOT: f32 = 10.0;

/// Width of that dot without the name.
const LONE_DOT: f32 = 14.0;

/// Width of the button with that dot alone, which is to be easy to click.
const DOT_BUTTON: f32 = 44.0;

/// Space between that dot and the name of what is connected.
const DOT_GAP: f32 = 6.0;

/// Space that a missing permission has at least in a narrow bar.
const PERMISSION_WIDTH: f32 = 76.0;

/// Narrowest that the list of the profiles gets.
const MIN_PROFILE: f32 = 60.0;

/// Width of the buttons that macOS draws over the bar to close, minimize and zoom the window.
const WINDOW_BUTTONS: f32 = 68.0;

/// Space above and below the row of the bar.
const BAR_MARGIN: f32 = 10.0;

/// Space above that row on macOS, where it centers on the buttons of the window, which are near its
/// top.
const MACOS_BAR_TOP: f32 = 4.0;

/// Size of a button that picks the steno key of a key, which has a short text but is to be easy to
/// click.
const KEY_CHOICE: egui::Vec2 = vec2(44.0, 36.0);

/// Buttons in a row of the steno keys to pick from.
const KEY_CHOICES: f32 = 7.0;

/// Height of a row of settings without buttons, which are close to each other as they are one list.
const DENSE_ROW: f32 = 22.0;

/// Space between those rows.
const DENSE_GAP: f32 = 2.0;

/// Space before a device, which tells it from its kind above.
const INDENT: f32 = 14.0;

/// Seconds that a key takes to light up or go dark.
const KEY_FADE: f32 = 0.08;

/// Seconds that a dictionary takes to slide to its new place.
const ROW_SLIDE: f32 = 0.18;

/// Width of a list that drops down, whatever is selected.
pub(crate) const LIST_WIDTH: f32 = 128.0;

/// Height of the last stroke under the board, whether there is one or not.
const STROKE_HEIGHT: f32 = 24.0;

/// Rows of suggestions that show at once, however many there are, so that the cards below stay in
/// place.
const SUGGESTION_ROWS: f32 = 2.0;

/// Height of the entries of a dictionary, if there are enough to scroll.
///
/// The window would otherwise keep the height that it had before they came.
const VIEW_HEIGHT: f32 = 400.0;

/// Entries that the lookup has room for in a window that scrolls as a whole.
const LOOKUP_ROWS: f32 = 8.0;

/// Part of the width of a row in the lookup that the name of the dictionary takes at most.
const ENTRY_SOURCE: f32 = 0.25;

/// Height that a window of entries needs around its list: the title, the filter and the line below.
const AROUND_ENTRIES: f32 = 190.0;

/// Space between the rows of the suggestions.
const SUGGESTION_GAP: f32 = 4.0;

/// Widest that the text of a suggestion gets in its row, which leaves the rest to the outlines.
const SUGGESTION_TEXT: f32 = 0.6;

/// Shortcut that undoes a change of the dictionaries.
const UNDO_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);

/// Shortcut that does an undone change of the dictionaries again.
const REDO_SHORTCUT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);

/// Height of the row of a dictionary, for buttons of full size.
const DICTIONARY_ROW: f32 = 32.0;

/// Space between the rows of the dictionaries.
const ROW_GAP: f32 = 2.0;

/// Width of a card below which the names of the tabs get smaller, to stay on one line.
const NARROW_TABS: f32 = 410.0;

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
const TAB_FADE: f32 = 0.12;

/// Shortest that the log gets before the window scrolls.
const MIN_LOG: f32 = 120.0;

/// Shortcut of the settings, as applications for macOS have it.
const SETTINGS_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma);

/// Shortcut that quits on macOS, even if closing the window does not.
const QUIT_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);

/// Shortcut that closes the window on macOS, as its button does.
const CLOSE_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::W);

/// Why the buttons of the plugins are disabled while one is installed or updated.
const BUSY_WITH_PLUGINS: &str = "Busy with a plugin";

/// Heading of the settings that do nothing for Gemini PR, which names the others.
pub(crate) const NOT_FOR_GEMINI_PR: &str = "Plover HID and ordinary keyboards";

/// What a read-only dictionary means for the user.
const READ_ONLY: &str = "Read-only: its entries cannot be added, changed or removed here";

/// Room for the lock of a read-only dictionary.
const LOCK_WIDTH: f32 = 18.0;

/// Width of a dialog that asks for a confirmation.
const CONFIRM_WIDTH: f32 = 360.0;

/// Why the buttons of the profiles are disabled while the user names a new one.
const NAME_FIRST: &str = "Name the new profile first";

/// Returns the colors of the theme in use.
fn palette(ui: &Ui) -> Palette {
    Palette::of(ui.visuals())
}

/// Widest that the settings get.
const MAX_SETTINGS: f32 = 1000.0;

/// Width of the list of the profiles beside their settings.
const PROFILE_LIST: f32 = 320.0;

/// Narrowest inside of a card with the list of the profiles beside their settings.
const WIDE_PROFILES: f32 = 690.0;

/// Space between the edge of a card and its contents.
const CARD_MARGIN: f32 = 14.0;

/// Radius of the corners of a card.
const CARD_CORNER: u8 = 12;

/// Returns the title of a card as it shows.
fn card_title(ui: &Ui, title: &str) -> RichText {
    RichText::new(title).size(17.0).color(palette(ui).accent)
}

/// Draws a card.
fn card<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let colors = palette(ui);
    Frame::new()
        .fill(colors.card)
        .stroke((1.0, colors.border))
        .corner_radius(CARD_CORNER)
        .inner_margin(Margin::same(CARD_MARGIN as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner
}

/// Draws the heading of a card, with the same line below as a row of tabs.
fn draw_heading(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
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
fn draw_card_line(ui: &Ui, area: egui::Rect) {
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
fn fixed_area(ui: &mut Ui, height: f32) -> Ui {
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
struct LongText {
    /// Identity among the texts that scroll, by which each keeps its place.
    id: Id,
    /// Text.
    text: egui::WidgetText,
    /// Widest that it gets.
    width: f32,
    /// Whether its end shows first instead of its start.
    from_end: bool,
    /// Whether the user can select it, which takes clicks and drags from what is below.
    selectable: bool,
    /// Name of the texts that it scrolls together with, if any.
    group: Option<&'static str>,
    /// What shows under the pointer instead of the text in full, if any.
    hint: Option<String>,
}

impl LongText {
    /// Creates a text as wide as what is left of a [`Ui`].
    fn new(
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
    fn show(self, ui: &mut Ui) -> egui::Response {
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
fn framed_field(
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

/// Returns the outline of what has the keyboard focus.
fn focus_stroke(ui: &Ui) -> egui::Stroke {
    egui::Stroke::new(1.0, palette(ui).accent)
}

/// Returns the margin of a text field as high as a button.
fn field_margin(ui: &Ui) -> Margin {
    ui.spacing().button_padding.into()
}

/// Returns the name of a profile, with a note if qlover starts with it.
fn profile_label(app: &App, name: &str) -> String {
    let is_default = app.session.config().profile_name(None) == name;
    // The note would only repeat this name.
    if is_default && name != DEFAULT_PROFILE {
        format!("{name} (default)")
    } else {
        name.to_owned()
    }
}

/// Choice of one among others, with a mark that is filled if it is selected.
///
/// It is for choices that stay in sight. A list that drops down marks the selected item instead.
struct Radio {
    /// Whether it is the one.
    selected: bool,
    /// What it stands for, cut if it is too long.
    text: String,
    /// What it reacts to.
    sense: Sense,
    /// Identity, if it is not to depend on the place.
    id: Option<Id>,
}

impl Radio {
    /// Creates a choice that can be clicked.
    fn new(selected: bool, text: impl Into<String>) -> Self {
        Self {
            selected,
            text: text.into(),
            sense: Sense::click(),
            id: None,
        }
    }
}

impl egui::Widget for Radio {
    fn ui(self, ui: &mut Ui) -> egui::Response {
        let colors = palette(ui);
        let (mark, gap) = (ui.spacing().icon_width, ui.spacing().icon_spacing);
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
                area.expand2(vec2(3.0, 0.0)),
                4.0,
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
fn show_frames(ui: &mut Ui) {
    let widgets = ui.ctx().global_style().visuals.widgets.clone();
    ui.visuals_mut().widgets = widgets;
}

/// Draws one of the steno keys to choose among, which looks like a button even if it is not
/// selected.
fn choice<'a>(ui: &mut Ui, selected: bool, text: impl egui::IntoAtoms<'a>) -> egui::Response {
    ui.add(
        egui::Button::selectable(selected, text)
            .frame_when_inactive(true)
            .min_size(KEY_CHOICE),
    )
}

/// Returns the padding at each side of the name of a tab, given the width that the tabs have.
fn tab_padding(width: f32) -> f32 {
    if width < NARROW_TABS {
        8.0
    } else {
        CARD_MARGIN
    }
}

/// Draws the names of tabs with a line below, `raise` above where the next row of a card would be.
///
/// The names have a padding to click on, and start at the edge of the card.
fn draw_tab_row(ui: &mut Ui, raise: f32, names: impl FnOnce(&mut Ui)) {
    let mut inside = ui.available_rect_before_wrap();
    let padding = tab_padding(inside.width());
    let mut area = inside.expand2(vec2(CARD_MARGIN, 0.0));
    area.set_top(inside.top() - raise);
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(area));
    row.spacing_mut().button_padding = vec2(padding, 0.0);
    row.spacing_mut().item_spacing = vec2(0.0, 0.0);
    row.spacing_mut().interact_size.y = TAB_HEIGHT;
    row.horizontal_wrapped(names);
    inside.set_bottom(row.min_rect().bottom());
    // The area itself would widen the card.
    ui.allocate_rect(inside, Sense::hover());
    draw_card_line(ui, inside);
}

/// Draws the name of a tab as high as the row of its [`Ui`], which is filled and underlined if the
/// tab is open and lights up under the pointer. The `first` one is in the corner of the card.
/// The tab goes on `below` the row, where it can be clicked too.
fn tab_name<'a>(
    ui: &mut Ui,
    open: bool,
    first: bool,
    below: f32,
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
    if below > 0.0 {
        area.max.y += below;
        ui.interact(area, name.id, name.sense);
    }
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
        painter.rect_stroke(area, rounding, (1.0, colors.accent), inside);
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
fn focus_came(ui: &Ui, list: egui::Id, item: &egui::Response) -> bool {
    let id = list.with("focus");
    item.has_focus()
        && ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or(id, egui::Id::NULL), item.id))
            != item.id
}

/// Items of a list that drops down, which the user finds by typing.
struct Items {
    /// Whether the list was just opened.
    opened: bool,
    /// Names of the items drawn so far.
    names: Vec<String>,
    /// Widgets of the items drawn so far.
    ids: Vec<egui::Id>,
}

impl Items {
    /// Draws an item, which gets the keyboard focus if it is the current one of a list just
    /// opened. Returns whether it was picked.
    fn draw(&mut self, ui: &mut Ui, current: bool, name: impl Into<String>) -> bool {
        let name = name.into();
        let item = ui.selectable_label(current, &name);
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
fn draw_items(ui: &mut Ui, draw: impl FnOnce(&mut Ui, &mut Items)) {
    let mut items = Items {
        opened: just_opened(ui),
        names: Vec::new(),
        ids: Vec::new(),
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
fn is_macos(ctx: &egui::Context) -> bool {
    ctx.os() == egui::os::OperatingSystem::Mac
}

/// Draws the whole window.
pub(crate) fn draw(app: &mut App, ui: &mut Ui) {
    let loads = app.loading().is_some();
    if !loads {
        add_dropped_files(app, ui.ctx());
        take_undo_keys(app, &ui.ctx().clone());
    }
    if is_macos(ui.ctx()) && ui.input_mut(|i| i.consume_shortcut(&QUIT_SHORTCUT)) {
        app.request(EngineRequest::Quit, ui.ctx());
    }
    if is_macos(ui.ctx()) && ui.input_mut(|i| i.consume_shortcut(&CLOSE_SHORTCUT)) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }
    if ui.input_mut(|i| i.consume_shortcut(&SETTINGS_SHORTCUT)) {
        app.show_settings = !app.show_settings;
    }
    let window_focus = draw_window(app, &ui.ctx().clone());
    let mut lookup_focus = None;
    draw_profile_removal(app, &ui.ctx().clone());
    draw_keymap_reset(app, &ui.ctx().clone());
    draw_plugin_replacement(app, &ui.ctx().clone());
    draw_plugin_removal(app, &ui.ctx().clone());
    draw_permissions(app, &ui.ctx().clone());
    block_while_loading(app, ui.ctx());
    egui::Panel::top("bar")
        .frame(Frame::new().fill(palette(ui).background))
        .show_separator_line(false)
        .show(ui, |ui| {
            let sense = egui::UiBuilder::new().sense(Sense::click_and_drag());
            let bar = ui.scope_builder(sense, |ui| {
                let margin = Margin {
                    top: bar_top(ui.ctx()) as i8,
                    ..Margin::symmetric(14, BAR_MARGIN as i8)
                };
                Frame::new()
                    .inner_margin(margin)
                    .show(ui, |ui| draw_bar(app, ui));
            });
            if is_macos(ui.ctx()) {
                act_as_title_bar(ui.ctx(), &bar.response);
            }
        });
    let body = Frame::new()
        .fill(palette(ui).background)
        .inner_margin(Margin {
            left: 14,
            right: 14,
            top: 0,
            bottom: 14,
        });
    egui::CentralPanel::default().frame(body).show(ui, |ui| {
        if app.show_settings {
            draw_settings(app, ui);
            return;
        }
        if app.shows_welcome() {
            draw_welcome(app, ui);
        } else if app.installed.as_ref().is_some_and(|i| i.from_welcome) {
            draw_welcome_end(app, ui);
        }
        let height = ui.available_height();
        if ui.available_width() < WIDE {
            ScrollArea::vertical().show(ui, |ui| {
                let bottom = ui.cursor().top() + height;
                draw_board(app, ui);
                lookup_focus = draw_tabs(app, ui, bottom, false);
            });
            return;
        }
        ui.columns(2, |columns| {
            ScrollArea::vertical()
                .id_salt("left")
                .show(&mut columns[0], |ui| {
                    draw_board(app, ui);
                });
            let right = &mut columns[1];
            let bottom = right.cursor().top() + height;
            lookup_focus = draw_tabs(app, right, bottom, true);
        });
    });
    // Strokes made in another application belong to its text.
    let focus = window_focus.or(lookup_focus);
    app.set_focus(focus.filter(|_| ui.input(|i| i.focused)));
}

/// Draws an error on as many lines as it needs, without the lines that quote a file.
fn draw_error(ui: &mut Ui, error: &str) {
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

/// Draws why the last installation or update of plugins failed, if it did.
fn draw_install_error(app: &App, ui: &mut Ui) {
    match &app.install_error {
        Some(failure) if failure.error.is::<GitMissing>() => draw_git_advice(ui),
        Some(failure) => {
            let InstallFailure { done, error } = failure;
            draw_error(ui, &format!("Not {done}: {error:#}"));
        }
        None => {}
    }
}

/// Draws how to get `git`, which installing and updating plugins needs.
fn draw_git_advice(ui: &mut Ui) {
    ui.colored_label(palette(ui).bad, "This needs git, which is missing.");
    ui.horizontal_wrapped(|ui| match ui.ctx().os() {
        egui::os::OperatingSystem::Mac => {
            let command = "xcode-select --install";
            ui.label("Run this in a terminal, then try again:");
            ui.monospace(command);
            if ui.button("Copy command").clicked() {
                ui.ctx().copy_text(command.to_owned());
            }
        }
        egui::os::OperatingSystem::Windows => {
            ui.label("Get it here, then start Qlover again:");
            let page = "https://git-scm.com/downloads/win";
            draw_link(ui, page, page);
        }
        _ => {
            ui.label("Install the package git of your system, then try again.");
        }
    });
}

/// Draws what a new user has to do first, which is to install a system.
fn draw_welcome(app: &mut App, ui: &mut Ui) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(card_title(ui, "Welcome to Qlover"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let dismiss = ui.button("Dismiss");
                let hint = "The Plugins tab can install it later";
                if dismiss.on_hover_text(hint).clicked() {
                    app.dismiss_welcome();
                }
            });
        });
        ui.label(format!(
            "It needs a steno system to translate strokes. {DEFAULT_PLUGIN} has English, Lapwing \
             and Pinchord."
        ));
        ui.horizontal_wrapped(|ui| {
            let installing = app.is_installing();
            let text = if installing {
                "Installing…".to_owned()
            } else {
                format!("Install {DEFAULT_PLUGIN}")
            };
            if ui
                .add_enabled(!installing, egui::Button::new(text))
                .clicked()
            {
                app.plugin_url = DEFAULT_PLUGIN_URL.to_owned();
                app.install_plugin();
            }
            ui.weak(format!("from {DEFAULT_PLUGIN_URL}"));
        });
        draw_install_error(app, ui);
    });
}

/// Draws that the plugin of the welcome is installed, in the place of the welcome.
fn draw_welcome_end(app: &mut App, ui: &mut Ui) {
    let Some(installed) = app.installed.clone() else {
        return;
    };
    card(ui, |ui| {
        ui.horizontal(|ui| {
            let title = format!("{} is installed", installed.name);
            ui.label(card_title(ui, &title).color(palette(ui).good));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    app.installed = None;
                }
            });
        });
        match &installed.problem {
            Some(problem) => draw_error(ui, problem),
            None => {
                ui.label("Qlover is ready for your strokes. The settings have the other systems.");
            }
        }
    });
}

/// Adds the files dropped on the window to the dictionaries.
fn add_dropped_files(app: &mut App, ctx: &egui::Context) {
    let dropped = ctx.input(|i| i.raw.dropped_files.clone());
    if !dropped.is_empty() {
        app.show_settings = false;
        app.log_tab = LogTab::Dictionaries;
    }
    for file in dropped {
        app.add_dictionary(&file.path().display().to_string());
    }
}

/// Keeps clicks and keys from all of the window while the session changes in another thread, with
/// nothing to see.
fn block_while_loading(app: &App, ctx: &egui::Context) {
    if app.loading().is_some() {
        egui::Modal::new(Id::unique("loading"))
            .backdrop_color(Color32::TRANSPARENT)
            .frame(Frame::NONE)
            .show(ctx, |_| ());
    }
}

/// Moves the window as the user drags the bar, and zooms it on a double click.
fn act_as_title_bar(ctx: &egui::Context, bar: &egui::Response) {
    if bar.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if bar.double_clicked() {
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
}

/// Returns the space above the row of the bar.
fn bar_top(ctx: &egui::Context) -> f32 {
    if is_macos(ctx) {
        MACOS_BAR_TOP
    } else {
        BAR_MARGIN
    }
}

/// Returns the space that the buttons of the window take at the left of the bar.
fn window_buttons(ctx: &egui::Context) -> f32 {
    let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
    if is_macos(ctx) && !fullscreen {
        WINDOW_BUTTONS
    } else {
        0.0
    }
}

/// Draws what the user most often changes, and the connection, on one line however narrow it is.
///
/// While the settings show, their pages are beside the button that closes them. If there is no room
/// for all, they replace the rest, most of which the settings have too.
fn draw_bar(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().interact_size.y = ROW;
    let id = ui.scope_id().with("widths");
    // As they were last drawn: the list of the profiles, the switch and the button of the settings.
    let last = ui.data(|d| d.get_temp::<[f32; 3]>(id)).unwrap_or_default();
    let [profile, output, settings] = last;
    let mut widths = last;
    let gap = ui.spacing().item_spacing.x;
    let buttons = window_buttons(ui.ctx());
    let start = if buttons > 0.0 { buttons + gap } else { 0.0 };
    let line = ui.available_width();
    let rest = line - start - output - settings - 3.0 * gap;
    let least = if hides_permission(app) {
        PERMISSION_WIDTH
    } else {
        DOT_BUTTON
    };
    // A long name takes what the others leave, but does not hide the connection.
    let widest = (rest - STATUS_WIDTH).max(LIST_WIDTH.min(rest - least));
    let widest = widest.max(MIN_PROFILE);
    let padding = tab_padding(line);
    let pages = page_tabs_width(ui, padding);
    let all_fit = profile + least + gap + pages <= rest;
    ui.horizontal(|ui| {
        if buttons > 0.0 {
            ui.add_space(buttons);
        }
        let draw_pages = |app: &mut App, ui: &mut Ui| {
            // They fill the bar from its top to its bottom, with their names level with the rest.
            let (row, _) = ui.allocate_exact_size(vec2(pages, ROW), Sense::hover());
            let top = bar_top(ui.ctx());
            let area = egui::UiBuilder::new()
                .max_rect(row.expand2(vec2(0.0, top)))
                .layout(Layout::left_to_right(Align::Center));
            let mut tabs = ui.new_child(area);
            tabs.spacing_mut().button_padding = vec2(padding, 0.0);
            tabs.spacing_mut().item_spacing.x = 0.0;
            tabs.spacing_mut().interact_size.y = ROW + 2.0 * top;
            draw_page_tabs(app, &mut tabs, BAR_MARGIN - top);
        };
        let only_pages = app.show_settings && !all_fit;
        if only_pages {
            draw_pages(app, ui);
        } else {
            let list = ui.horizontal(|ui| {
                ui.set_max_width(widest);
                ui.spacing_mut().combo_width = LIST_WIDTH.min(widest);
                draw_profile_list(app, ui);
            });
            widths[0] = list.response.rect.width();
            let switch = ui.horizontal(|ui| draw_output_switch(app, ui));
            widths[1] = switch.response.rect.width();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            widths[2] = draw_settings_button(app, ui).rect.width();
            if only_pages {
                return;
            }
            if app.show_settings && all_fit {
                draw_pages(app, ui);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                draw_status(app, ui);
            });
        });
    });
    if widths.iter().zip(last).any(|(a, b)| (a - b).abs() >= 1.0) {
        ui.data_mut(|d| d.insert_temp(id, widths));
        ui.ctx()
            .request_discard("the bar was laid out for other widths");
    }
}

/// Returns the width of the tabs of the settings, given the padding at each side of a name.
fn page_tabs_width(ui: &Ui, padding: f32) -> f32 {
    let width = |page: SettingsPage| {
        let wrap = Some(egui::TextWrapMode::Extend);
        let name = egui::WidgetText::from(page.label());
        let name = name.into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Button);
        name.size().x + 2.0 * padding
    };
    SettingsPage::ALL.map(width).iter().sum::<f32>().ceil()
}

/// Lets a control of the bar be clicked from the top of the bar to its bottom, as the tabs are.
fn fill_bar(ui: &Ui, control: &egui::Response) {
    let mut area = control.rect;
    let row = egui::Rangef::point(area.center().y).expand(ROW / 2.0);
    area.min.y = row.min - bar_top(ui.ctx());
    area.max.y = row.max + BAR_MARGIN;
    // The area that a widget was last given is the one that it is clicked in.
    ui.interact(area, control.id, control.sense);
}

/// Draws the names of the pages of the settings, whose tabs go on `below` their row.
fn draw_page_tabs(app: &mut App, ui: &mut Ui, below: f32) {
    for page in SettingsPage::ALL {
        if tab_name(ui, page == app.settings_page, false, below, page.label()).clicked() {
            app.settings_page = page;
        }
    }
}

/// Draws the button that shows the settings, and has a cross to close them while they show.
fn draw_settings_button(app: &mut App, ui: &mut Ui) -> egui::Response {
    let (name, open_name) = ("Settings", "Settings ×");
    let wrap = Some(egui::TextWrapMode::Extend);
    let widest = egui::WidgetText::from(open_name);
    let widest = widest.into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Button);
    // It keeps its width, so that nothing moves.
    let width = widest.size().x + 2.0 * ui.spacing().button_padding.x;
    let (text, does) = if app.show_settings {
        (open_name, "Close")
    } else {
        (name, "Show")
    };
    let button = egui::Button::selectable(app.show_settings, text)
        .frame_when_inactive(true)
        .min_size(vec2(width.ceil(), 0.0));
    let button = ui.add(button);
    fill_bar(ui, &button);
    set_label(ui, &button, name);
    let shortcut = ui.ctx().format_shortcut(&SETTINGS_SHORTCUT);
    let button = button.on_hover_text(format!("{does} the settings ({shortcut})"));
    if button.clicked() {
        app.show_settings = !app.show_settings;
    }
    button
}

/// Names a widget for screen readers, which its text alone does not do.
fn set_label(ui: &Ui, widget: &egui::Response, label: &str) {
    ui.ctx()
        .accesskit_node_builder(widget.id, |node| node.set_label(label));
}

/// Draws the switch of the output.
fn draw_output_switch(app: &mut App, ui: &mut Ui) {
    let mut output = app.output_enabled;
    let label = RichText::new("Steno");
    let label = if output {
        label
    } else {
        label.color(palette(ui).waiting)
    };
    let switch = ui.checkbox(&mut output, label);
    fill_bar(ui, &switch);
    let switch =
        switch.on_hover_text("On: your strokes type text. Off: they only show in this window.");
    if switch.changed() {
        app.set_output(output);
    }
}

/// Returns whether a permission is missing whose advice the user hid, which only the bar tells.
fn hides_permission(app: &App) -> bool {
    !app.missing_permissions().is_empty() && app.shown_permissions().is_empty()
}

/// Returns the width of a button in the bar with a text after a dot.
fn status_width(ui: &Ui, text: &str) -> f32 {
    let wrap = Some(egui::TextWrapMode::Extend);
    let text = egui::WidgetText::from(text);
    let text = text.into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Button);
    (DOT + DOT_GAP + text.size().x + 2.0 * ui.spacing().button_padding.x).ceil()
}

/// Returns the color of how well devices work, or of one that is not read.
fn health_color(ui: &Ui, health: Option<Health>) -> Color32 {
    let colors = palette(ui);
    match health {
        Some(Health::Connected) => colors.good,
        Some(Health::Waiting) => colors.waiting,
        Some(Health::Failed) => colors.bad,
        None => colors.weak,
    }
}

/// Draws what is missing or connected, which opens the list of the devices. A dot stands for what
/// has no room, unless it is a missing permission.
///
/// It fills the space that the rest of its row leaves, as its width changes at any time and nothing
/// else is to move.
fn draw_status(app: &mut App, ui: &mut Ui) {
    let colors = palette(ui);
    let problem = |text: &str| {
        egui::Button::new(RichText::new(text).color(colors.bad))
            .fill(colors.bad.gamma_multiply(0.15))
            .truncate()
    };
    if hides_permission(app) {
        let name = "Permission missing";
        let whole = status_width(ui, name) + ui.spacing().item_spacing.x + DOT_BUTTON;
        let fits = whole <= ui.available_width();
        let missing = ui.add(problem(if fits { name } else { "Allow…" }));
        fill_bar(ui, &missing);
        set_label(ui, &missing, name);
        if missing.on_hover_text("Show how to grant it").clicked() {
            app.toggle_permissions();
        }
        if ui.available_width() < DOT_BUTTON {
            return;
        }
    }
    let (text, health) = match &app.failure {
        Some(failure) => (failure.clone(), Health::Failed),
        None => app.connection(),
    };
    let text = capitalized(&text);
    let fits = status_width(ui, &text) <= ui.available_width();
    let is_told = app.failure.is_some() && ui.available_width() > 2.0 * DOT_BUTTON;
    let button = if is_told {
        problem(&text)
    } else {
        let mut job = LayoutJob::default();
        if fits {
            let font = egui::TextStyle::Button.resolve(ui.style());
            job.append(&text, DOT + DOT_GAP, TextFormat::simple(font, colors.text));
        }
        egui::Button::new(job)
            .frame_when_inactive(false)
            .min_size(vec2(if fits { 0.0 } else { DOT_BUTTON }, 0.0))
    };
    let color = health_color(ui, Some(health));
    // The list stays open whatever shows before it.
    ui.push_id("devices", |ui| {
        let stays = egui::PopupCloseBehavior::CloseOnClickOutside;
        let menu = MenuButton::from_button(button).config(MenuConfig::new().close_behavior(stays));
        let (response, _) = menu.ui(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            show_frames(ui);
            draw_devices(app, ui);
        });
        if !is_told {
            let mut center = response.rect.center();
            // Alone, it is all that shows of the button.
            let size = if fits { DOT } else { LONE_DOT };
            if fits {
                center.x = response.rect.left() + ui.spacing().button_padding.x + DOT / 2.0;
            }
            ui.painter().circle_filled(center, size / 2.0, color);
        }
        fill_bar(ui, &response);
        set_label(ui, &response, &text);
        response.on_hover_text(format!("{text}\nShow the devices"));
    });
}

/// Draws the permissions that qlover lacks, with how to grant them, over the bottom of the window.
fn draw_permissions(app: &mut App, ctx: &egui::Context) {
    if app.shown_permissions().is_empty() {
        return;
    }
    let width = ctx.content_rect().width() - 28.0;
    egui::Area::new(egui::Id::unique("permissions"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -14.0))
        .show(ctx, |ui| {
            ui.set_width(width);
            Frame::new()
                .fill(palette(ui).card)
                .corner_radius(10)
                .show(ui, |ui| draw_permission_list(app, ui));
        });
}

/// Returns a number with what it counts, which adds an ending to a word for any number but one.
fn counted(count: usize, word: &str, one: &str, many: &str) -> String {
    let end = if count == 1 { one } else { many };
    format!("{count} {word}{end}")
}

/// Returns a text with its first letter in upper case, for those that the TUI shows in lower case.
pub(crate) fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars.clone()).collect()
}

/// Draws a card for each permission that qlover lacks.
fn draw_permission_list(app: &mut App, ui: &mut Ui) {
    let colors = palette(ui);
    for permission in app.shown_permissions() {
        Frame::new()
            .fill(colors.bad.gamma_multiply(0.15))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(capitalized(&permission.to_string())).color(colors.bad));
                ui.label(capitalized(permission.advice()));
                if let Some(command) = permission.command() {
                    ui.label(RichText::new(&command).monospace());
                    if ui.button("Copy command").clicked() {
                        ui.ctx().copy_text(command);
                    }
                }
                ui.horizontal(|ui| {
                    if permission.has_settings() && ui.button("Open System Settings").clicked() {
                        app.grant(&permission);
                    }
                    if ui.button("Hide").clicked() {
                        app.toggle_permissions();
                    }
                    draw_link(ui, "Documentation", &permission.guide());
                });
            });
    }
}

/// Draws the list of the profiles.
fn draw_profile_list(app: &mut App, ui: &mut Ui) {
    let current = app.shown_profile();
    let mut picked = current.to_owned();
    let mut new = false;
    let list = egui::ComboBox::from_id_salt("profile")
        .selected_text(profile_label(app, current))
        .truncate()
        .show_ui(ui, |ui| {
            draw_items(ui, |ui, items| {
                for name in app.session.config().profile_names() {
                    if items.draw(ui, name == current, profile_label(app, name)) {
                        picked = name.to_owned();
                    }
                }
                ui.separator();
                new = items.draw(ui, false, "New profile…");
            });
        })
        .response;
    fill_bar(ui, &list);
    set_label(ui, &list, "Profile");
    list.on_hover_text("Profile in use");
    if picked != current {
        app.switch_profile(&picked);
    }
    if new {
        app.ask_new_profile(false);
    }
}

/// Returns whether a setting shows without opening the settings, or with another one there.
fn is_elsewhere(setting: &Setting) -> bool {
    matches!(
        setting,
        Setting::GeminiPr(_) | Setting::Keyboard(_) | Setting::Board(_)
    )
}

/// Draws each kind of device with a switch, and below it its devices with their states. The user
/// picks those at serial ports.
fn draw_devices(app: &mut App, ui: &mut Ui) {
    if app.devices.is_empty() {
        ui.weak("Looking for devices");
        return;
    }
    ui.spacing_mut().interact_size.y = DENSE_ROW;
    ui.spacing_mut().item_spacing.y = DENSE_GAP;
    let inputs = app.session.inputs();
    let mut turned_machine = None;
    for row in input::rows(&app.devices, &inputs) {
        ui.horizontal(|ui| {
            match row {
                DeviceRow::Machine(machine, _) => {
                    let mut on = inputs.has_machine(machine);
                    if ui.checkbox(&mut on, row.label()).changed() {
                        turned_machine = Some((machine, on));
                    }
                }
                DeviceRow::Device(status) => {
                    ui.add_space(INDENT);
                    let color = health_color(ui, DeviceStatus::health(status));
                    // As wide as the box of the others.
                    let size = egui::Vec2::splat(ui.spacing().icon_width);
                    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
                    ui.painter().circle_filled(area.center(), 4.0, color);
                    ui.label(row.label());
                }
            }
            if let Some(note) = row.note() {
                ui.weak(capitalized(note));
            }
        });
    }
    if let Some((machine, on)) = turned_machine {
        app.turn_machine(machine, on);
    }
}

/// Paints a key without its label, given the width of a plain key and how far it is lit, and
/// returns the face of it.
fn paint_key(ui: &Ui, area: egui::Rect, unit: f32, lit: f32) -> egui::Rect {
    let colors = palette(ui);
    let edge = unit * 0.07;
    let radius = unit * 0.16;
    let painter = ui.painter();
    let shadow = colors
        .key_edge
        .lerp_to_gamma(colors.accent.gamma_multiply(0.5), lit);
    painter.rect_filled(area, radius, shadow);
    // A pressed key sinks onto its edge.
    let face = egui::Rect::from_min_size(
        area.min + vec2(0.0, edge * lit),
        area.size() - vec2(0.0, edge),
    );
    let fill = colors.key.lerp_to_gamma(colors.accent, lit);
    painter.rect_filled(face, radius, fill);
    face
}

/// Draws the keys of the system, with those of the last stroke lit, what the stroke typed, and the
/// outlines of the last words.
fn draw_board(app: &mut App, ui: &mut Ui) {
    let colors = palette(ui);
    card(ui, |ui| {
        let board = Setting::Board(app.session.board_shape());
        draw_heading(ui, |ui| draw_setting(app, ui, board));
        let keys = |n: u16| f32::from(n) / f32::from(KEY);
        let (columns, rows) = (keys(app.board.width), keys(app.board.height));
        let unit = (ui.available_width() / columns.max(1.0)).min(MAX_KEY);
        let size = vec2(ui.available_width(), unit * rows);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let left = area.center().x - unit * columns / 2.0;
        let pressed = app.paper.chars().map(|c| c != ' ').collect::<Vec<_>>();
        for (i, key) in app.board.keys.iter().enumerate() {
            let pressed = key.index.and_then(|i| pressed.get(i).copied());
            let place = key.place;
            let lit = ui.ctx().animate_bool_with_time(
                ui.scope_id().with(("key", i)),
                pressed.unwrap_or(false),
                KEY_FADE,
            );
            let area_of_key = egui::Rect::from_min_size(
                pos2(
                    left + unit * keys(place.x),
                    area.top() + unit * keys(place.y),
                ),
                unit * vec2(keys(place.width), keys(place.height)),
            )
            .shrink(unit * 0.06);
            let face = paint_key(ui, area_of_key, unit, lit);
            let painter = ui.painter();
            painter.text(
                face.center(),
                Align2::CENTER_CENTER,
                key.letter,
                FontId::proportional(unit * 0.38),
                colors.weak.lerp_to_gamma(colors.on_accent, lit),
            );
        }
        let center = Layout::centered_and_justified(egui::Direction::TopDown);
        fixed_area(ui, STROKE_HEIGHT).with_layout(center, |ui| draw_last_stroke(app, ui));
        draw_suggestions(app, ui);
    });
}

/// Draws the last stroke with its translation in the center.
fn draw_last_stroke(app: &App, ui: &mut Ui) {
    let Some((stroke, translation)) = &app.last_stroke else {
        ui.weak("Stroke something");
        return;
    };
    let mut text = LayoutJob::default();
    let format = |font, color| TextFormat {
        font_id: font,
        color,
        valign: Align::Center,
        ..TextFormat::default()
    };
    let stroke_format = format(FontId::monospace(18.0), palette(ui).accent);
    text.append(stroke, 0.0, stroke_format);
    let color = ui.visuals().text_color();
    let translation_format = format(FontId::proportional(18.0), color);
    text.append(&format!("  {translation}"), 0.0, translation_format);
    LongText::new(ui, ("last stroke", stroke, translation), text).show(ui);
}

/// Draws a suggested text with its outlines on one row, by its index among the suggestions.
fn draw_suggestion(ui: &mut Ui, index: usize, suggestion: &Suggestion, height: f32) {
    let colors = palette(ui);
    let mut outlines = LayoutJob::default();
    for (i, outline) in suggestion.outlines.iter().enumerate() {
        let (space, color) = if i == 0 {
            (0.0, colors.accent)
        } else {
            (ui.spacing().item_spacing.x, colors.weak)
        };
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        outlines.append(&outline.to_string(), space, TextFormat::simple(font, color));
    }
    let size = vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_height(height);
        let id = ("suggestion", index, &suggestion.text);
        let text = RichText::new(suggestion.text.trim_end()).strong();
        LongText {
            width: size.x * SUGGESTION_TEXT,
            ..LongText::new(ui, id, text)
        }
        .show(ui);
        if suggestion.outlines.is_empty() {
            ui.add(egui::Label::new(RichText::new("No outlines").weak()).truncate());
        } else {
            LongText::new(ui, ("outlines", id), outlines).show(ui);
        }
    });
}

/// Draws suggestions in an area of a height, which scrolls to the others, or a hint if there
/// are none.
fn draw_suggestion_list(
    ui: &mut Ui,
    id: &str,
    suggestions: &[Suggestion],
    hint: &str,
    height: f32,
) {
    let row = ui.text_style_height(&egui::TextStyle::Body);
    let mut child = fixed_area(ui, height);
    // The next row would otherwise show in the margin of the card.
    child.shrink_clip_rect(child.max_rect());
    child.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    child.spacing_mut().item_spacing.y = SUGGESTION_GAP;
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show(&mut child, |ui| {
            if suggestions.is_empty() {
                ui.weak(hint);
            }
            for (i, suggestion) in suggestions.iter().enumerate() {
                draw_suggestion(ui, i, suggestion, row);
            }
        });
}

/// Draws the outlines of the last words.
fn draw_suggestions(app: &App, ui: &mut Ui) {
    draw_section(ui, "Suggestions");
    let hint = "Outlines of your last words show here";
    let row = ui.text_style_height(&egui::TextStyle::Body);
    let height = SUGGESTION_ROWS * (row + SUGGESTION_GAP) - SUGGESTION_GAP;
    draw_suggestion_list(ui, "suggestions", &app.suggestions, hint, height);
}

/// Draws the fields of a text and an outline with the entries that start with them, or the entry
/// being changed, down to a height of the window, or further in one that scrolls as a whole.
/// Returns the field with the focus.
fn draw_lookup(app: &mut App, ui: &mut Ui, bottom: f32, scrolls: bool) -> Option<EntryField> {
    if app.edited.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.stop_editing();
    }
    if let Some(edited) = app.edited.take() {
        ui.set_min_height(height_left(ui, bottom));
        return draw_edited_entry(app, ui, edited);
    }
    let mut filter = std::mem::take(&mut app.lookup);
    let takes_focus = std::mem::take(&mut app.focus_lookup);
    let (changed, focus) = draw_filter(ui, &mut filter, takes_focus);
    app.lookup = filter;
    if changed {
        app.find_entries();
    }
    let (found, count) = &app.found_entries;
    ui.weak(if app.lookup.is_blank() {
        "Type how a text or an outline starts".to_owned()
    } else if found.len() < *count {
        format!("First {} of {count} entries", found.len())
    } else {
        counted(*count, "entr", "y", "ies")
    });
    draw_entry_error(app, ui);
    let rows = if scrolls { 0.0 } else { LOOKUP_ROWS };
    let below = ROW + ui.spacing().item_spacing.y;
    let height = (height_left(ui, bottom) - below).max(rows * (ROW + ROW_GAP) - ROW_GAP);
    let mut child = fixed_area(ui, height);
    child.spacing_mut().interact_size.y = ROW;
    child.spacing_mut().item_spacing.y = ROW_GAP;
    child.shrink_clip_rect(child.max_rect());
    child.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    ScrollArea::vertical()
        .id_salt(LogTab::Lookup)
        .auto_shrink(false)
        .show(&mut child, |ui| draw_found_entries(app, ui));
    ui.horizontal(|ui| {
        ui.set_min_height(ROW);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            draw_undo_buttons(app, ui, true);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let edit = last_edit(app);
                ui.add(egui::Label::new(RichText::new(edit).weak()).truncate());
            });
        });
    });
    focus
}

/// Draws why the last change of an entry failed, if it did.
fn draw_entry_error(app: &App, ui: &mut Ui) {
    if let Some(error) = &app.entry_error {
        ui.colored_label(palette(ui).bad, capitalized(error));
    }
}

/// Draws the names of the tabs, which switch to them.
fn draw_tab_names(app: &mut App, ui: &mut Ui, narrow: bool) {
    let bad = palette(ui).bad;
    if narrow {
        ui.style_mut().override_font_id = Some(FontId::proportional(13.0));
    }
    let mut tab = |app: &mut App, tab, text: RichText| {
        let first = tab == LogTab::Lookup;
        let button = tab_name(ui, app.log_tab == tab, first, 0.0, text);
        if button.clicked() {
            app.log_tab = tab;
            app.focus_lookup = tab == LogTab::Lookup;
        }
    };
    tab(app, LogTab::Lookup, "Lookup".into());
    tab(app, LogTab::Dictionaries, "Dictionaries".into());
    tab(app, LogTab::Plugins, "Plugins".into());
    tab(app, LogTab::Strokes, "Strokes".into());
    let errors = app.unread_errors;
    let messages = match errors {
        0 => RichText::new("Messages"),
        1..100 => RichText::new(format!("Messages ({errors})")).color(bad),
        _ => RichText::new("Messages (99+)").color(bad),
    };
    tab(app, LogTab::Messages, messages);
}

/// Draws the open tab with the names of all, down to a height of the window. In a window that
/// scrolls as a whole, the dictionaries and plugins do not scroll by themselves.
///
/// Returns the field of the lookup with the focus.
fn draw_tabs(app: &mut App, ui: &mut Ui, bottom: f32, scrolls: bool) -> Option<EntryField> {
    if app.log_tab == LogTab::Messages {
        app.unread_errors = 0;
    }
    card(ui, |ui| {
        let narrow = ui.available_width() < NARROW_TABS;
        draw_tab_row(ui, CARD_MARGIN, |ui| draw_tab_names(app, ui, narrow));
        match app.log_tab {
            LogTab::Lookup => return draw_lookup(app, ui, bottom, scrolls),
            LogTab::Dictionaries => draw_dictionaries(app, ui, bottom, scrolls),
            LogTab::Plugins => draw_plugins_tab(app, ui, bottom, scrolls),
            LogTab::Strokes => draw_strokes(app, ui, bottom),
            LogTab::Messages => draw_messages(app, ui, bottom),
        }
        None
    })
}

/// Returns the height that is left in a card, down to a height of the window.
fn height_left(ui: &Ui, bottom: f32) -> f32 {
    (bottom - ui.cursor().top() - CARD_MARGIN).max(MIN_LOG)
}

/// Draws the strokes, the newest one last, with the controls to show and save them.
fn draw_strokes(app: &mut App, ui: &mut Ui, bottom: f32) {
    let colors = palette(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = ROW;
        ui.checkbox(&mut app.paper_tape, "Paper tape");
        let save = ui.add_enabled(app.strokes > 0, egui::Button::new("Save"));
        let save = save
            .on_hover_text("Save the strokes to a file")
            .on_disabled_hover_text("No strokes yet");
        if save.clicked() {
            app.save_paper_tape();
        }
        let count = RichText::new(counted(app.strokes, "stroke", "", "s"));
        ui.add(egui::Label::new(count.color(colors.weak)).truncate());
    });
    if app.paper_tape {
        let keys = app.session.layout().paper_tape_header();
        ui.label(RichText::new(keys).monospace().color(colors.weak));
    }
    let mut child = fixed_area(ui, height_left(ui, bottom));
    ScrollArea::vertical()
        .id_salt(LogTab::Strokes)
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for entry in &app.chords {
                draw_entry(ui, entry, app.paper_tape);
            }
        });
}

/// Draws the messages, the newest one last, on one line each however long.
fn draw_messages(app: &App, ui: &mut Ui, bottom: f32) {
    let colors = palette(ui);
    let mut child = fixed_area(ui, height_left(ui, bottom));
    ScrollArea::both()
        .id_salt(LogTab::Messages)
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            for (time, entry) in &app.messages {
                ui.horizontal_top(|ui| {
                    let time = time.strftime("%H:%M:%S").to_string();
                    ui.label(RichText::new(time).monospace().color(colors.weak));
                    draw_entry(ui, entry, app.paper_tape);
                });
            }
        });
}

/// Draws a log entry, with strokes in steno notation or as the paper tape.
fn draw_entry(ui: &mut Ui, entry: &Entry, paper_tape: bool) {
    let colors = palette(ui);
    match entry {
        Entry::Stroke {
            stroke,
            paper,
            output,
        } => {
            let stroke = if paper_tape {
                paper.clone()
            } else {
                format!("{stroke:<10}")
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(stroke).monospace().color(colors.accent));
                ui.label(output);
            });
        }
        Entry::NotTranslated(message) | Entry::Message(message) => {
            ui.weak(message);
        }
        Entry::Error(message) => {
            ui.colored_label(colors.bad, message);
        }
    }
}

/// Draws the heading of a section of a card, which stands out from the settings under it.
fn draw_section(ui: &mut Ui, title: &str) {
    ui.add_space(14.0);
    ui.label(section_title(ui, title));
    draw_section_line(ui);
}

/// Draws the line under the heading of a section, closer to it than other rows are.
fn draw_section_line(ui: &mut Ui) {
    ui.add_space(-6.0);
    let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    draw_card_line(ui, space.with_max_y(space.center().y));
}

/// Returns the heading of a section of a card as it shows.
fn section_title(ui: &Ui, title: &str) -> RichText {
    RichText::new(title).size(15.0).color(palette(ui).accent)
}

/// Draws the page of the settings that is open in the bar.
fn draw_settings(app: &mut App, ui: &mut Ui) {
    let area = ui.available_rect_before_wrap();
    let side = (area.width() - MAX_SETTINGS).max(0.0) / 2.0;
    let centered = egui::UiBuilder::new().max_rect(area.shrink2(vec2(side, 0.0)));
    ui.scope_builder(centered, |ui| {
        ScrollArea::vertical()
            .id_salt(app.settings_page)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                card(ui, |ui| match app.settings_page {
                    SettingsPage::Profiles => draw_profiles_page(app, ui),
                    SettingsPage::Keymaps => draw_keymap(app, ui),
                    SettingsPage::Application => draw_app_settings(app, ui),
                });
            });
    });
}

/// Draws the profiles with the settings of the one in use, which are on the right of the list if
/// there is room, and below it otherwise.
fn draw_profiles_page(app: &mut App, ui: &mut Ui) {
    let inside = ui.available_rect_before_wrap();
    if inside.width() < WIDE_PROFILES {
        ui.scope(|ui| draw_profiles(app, ui));
        ui.add_space(CARD_MARGIN - ui.spacing().item_spacing.y);
        draw_card_line(ui, inside.with_max_y(ui.cursor().top()));
        draw_profile_settings(app, ui, 0.0);
        return;
    }
    let line = inside.left() + PROFILE_LIST + CARD_MARGIN;
    let column = |area| egui::UiBuilder::new().max_rect(area);
    let mut list = ui.new_child(column(inside.with_max_x(line - CARD_MARGIN)));
    draw_profiles(app, &mut list);
    let mut settings = ui.new_child(column(inside.with_min_x(line + CARD_MARGIN)));
    draw_profile_settings(app, &mut settings, CARD_MARGIN);
    let bottom = list.min_rect().bottom().max(settings.min_rect().bottom());
    ui.allocate_rect(inside.with_max_y(bottom), Sense::hover());
    let height = inside.with_max_y(bottom).y_range().expand(CARD_MARGIN);
    ui.painter().vline(line, height, (1.0, palette(ui).border));
}

/// Draws the settings of the profile in use, a section at a time, with their tabs `raise` above
/// where the next row would be.
fn draw_profile_settings(app: &mut App, ui: &mut Ui, raise: f32) {
    let mut settings = app.session.settings();
    settings.retain(|setting| !is_elsewhere(setting));
    let mut sections = settings.iter().map(Setting::section).collect::<Vec<_>>();
    sections.dedup();
    let shown = app.settings_section.unwrap_or(sections[0]);
    draw_tab_row(ui, raise, |ui| {
        for section in sections {
            if tab_name(ui, section == shown, false, 0.0, section).clicked() {
                app.settings_section = Some(section);
            }
        }
    });
    ui.spacing_mut().interact_size.y = DENSE_ROW;
    let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, DENSE_GAP);
    settings.retain(|setting| setting.section() == shown);
    if settings.iter().any(|s| matches!(s, Setting::LogStrokes(_))) {
        draw_log_path(app, ui);
    }
    let mut headed = false;
    for setting in settings {
        // A heading tells it before the user tries them, which a note below them would not.
        if setting.note().is_some() && !headed {
            headed = true;
            ui.spacing_mut().item_spacing.y = gap;
            draw_section(ui, NOT_FOR_GEMINI_PR);
            ui.spacing_mut().item_spacing.y = DENSE_GAP;
        }
        ui.horizontal(|ui| {
            let is_number = matches!(
                setting,
                Setting::RepeatDelayMs(_)
                    | Setting::RepeatIntervalMs(_)
                    | Setting::KeyDelayMs(_)
                    | Setting::UndoLevels(_)
            );
            if is_number || matches!(setting, Setting::KeyboardLayout(_)) {
                // The label would center on a lower row than its field.
                ui.set_min_height(ROW);
            }
            draw_setting(app, ui, setting);
        });
    }
}

/// Draws the settings of the application.
fn draw_app_settings(app: &mut App, ui: &mut Ui) {
    draw_heading(ui, |ui| {
        ui.label(section_title(ui, "Window"));
    });
    let settings = app.session.config().app();
    let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, DENSE_GAP);
    ui.spacing_mut().interact_size.y = DENSE_ROW;
    ui.horizontal(|ui| {
        ui.label(AppSetting::Appearance(settings.appearance).label());
        for appearance in Appearance::ALL {
            let selected = settings.appearance == appearance;
            if ui
                .add(Radio::new(selected, capitalized(appearance.name())))
                .clicked()
                && !selected
            {
                app.set_app(AppSetting::Appearance(appearance));
            }
        }
    });
    let keep_running = (
        AppSetting::KeepRunning as fn(bool) -> _,
        settings.keep_running,
    );
    for (setting, mut on) in [
        (
            AppSetting::AlwaysOnTop as fn(bool) -> _,
            settings.always_on_top,
        ),
        (AppSetting::StartMinimized, settings.start_minimized),
    ]
    .into_iter()
    .chain(app.has_tray.then_some(keep_running))
    {
        let label = setting(on).label();
        if ui.checkbox(&mut on, label).changed() {
            app.set_app(setting(on));
        }
    }
    ui.spacing_mut().item_spacing.y = gap;
    draw_section(ui, "Configuration folder");
    let dir = app.session.config().dir().display().to_string();
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let open = ui.button("Open folder");
            if open.on_hover_text("Show it in the file manager").clicked() {
                app.show_config_dir();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label("In use");
                LongText::new(ui, "configuration folder", RichText::new(dir).weak()).show(ui);
            });
        });
    });
    let named = !app.config_dir.trim().is_empty();
    let mut chooses = false;
    let edit = TextEdit::singleline(&mut app.config_dir)
        .hint_text("Path of another folder to use instead");
    let asked = draw_field_row(ui, "Path of the configuration folder", edit, |ui| {
        let choose = ui.button("Choose…");
        chooses = choose.on_hover_text("Pick another folder to use").clicked();
        ui.add_enabled(named, egui::Button::new("Load"))
            .on_disabled_hover_text("Enter a path first")
            .clicked()
    });
    if chooses {
        app.open_config_dir();
    } else if asked.button || (named && asked.enter) {
        app.switch_config_dir();
    }
    ui.add_space(6.0);
    ui.weak(Args::TITLE);
}

/// Draws the heading of the keymap with a list of the systems, which tells the one of the profile.
fn draw_keymap_system(app: &mut App, ui: &mut Ui) {
    let in_use = app.session.system_name().clone();
    let shown = app.shown_keymaps().system().clone();
    let name = |system: &SystemSource| {
        if *system == in_use {
            format!("{system} (in use)")
        } else {
            system.to_string()
        }
    };
    let mut picked = None;
    draw_heading(ui, |ui| {
        let label = ui.label(card_title(ui, "System keymap"));
        egui::ComboBox::from_id_salt("keymap system")
            .selected_text(name(&shown))
            .truncate()
            .show_ui(ui, |ui| {
                draw_items(ui, |ui, items| {
                    for system in app.session.systems() {
                        if items.draw(ui, system == shown, name(&system)) {
                            picked = Some(system);
                        }
                    }
                });
            })
            .response
            .labelled_by(label.id)
            .on_hover_text(name(&shown));
    });
    if let Some(system) = picked.filter(|system| *system != shown) {
        app.show_keymaps_of(&system);
    }
}

/// Draws the keys of a device with the steno keys that they press, which a click changes.
fn draw_keymap(app: &mut App, ui: &mut Ui) {
    let machine = app
        .keymap_machine
        .or(app.last_keys.map(|(machine, _)| machine))
        .unwrap_or_default();
    draw_keymap_system(app, ui);
    // The tabs touch the line of the heading.
    let raise = ui.spacing().item_spacing.y;
    draw_tab_row(ui, raise, |ui| {
        for other in Machine::ALL {
            if tab_name(ui, other == machine, false, 0.0, other.label()).clicked() {
                app.keymap_machine = Some(other);
            }
        }
    });
    if app.other_keymaps.is_none() && !app.session.has_system() {
        ui.weak("Needs the system of the profile");
        return;
    }
    let keymaps = app.shown_keymaps().clone();
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = ROW;
        ui.horizontal_wrapped(|ui| {
            ui.label("Profiles with this system share the keymap.");
            let changed = keymaps.is_changed(machine);
            let reset = ui.add_enabled(changed, egui::Button::new("Reset keymap…"));
            let reset = reset
                .on_hover_text("Go back to the keys of the system")
                .on_disabled_hover_text("You changed no key of this device");
            if reset.clicked() {
                app.resetting_keymap = Some(machine);
            }
        });
    });
    ui.weak(
        "Click a key to pick the steno key that it presses. The last stroke is lit, and a dot marks \
         the keys that you changed.",
    );
    let places = key_places(machine);
    let edge = |of: fn(&Place) -> u16| places.iter().map(|(_, p)| of(p)).max().unwrap_or(0);
    let keys = |n: u16| f32::from(n) / f32::from(KEY);
    let columns = keys(edge(|p| p.x + p.width)).max(1.0);
    let rows = keys(edge(|p| p.y + p.height));
    let unit = (ui.available_width() / columns).min(MAX_KEY);
    let size = vec2(ui.available_width(), unit * rows);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let left = area.center().x - unit * columns / 2.0;
    let held = app.last_keys.filter(|(of, _)| *of == machine);
    let device_keys = keymaps.device_keys(machine);
    let mut picked = None;
    for (bit, place) in places {
        let min = pos2(
            left + unit * keys(place.x),
            area.top() + unit * keys(place.y),
        );
        let size = unit * vec2(keys(place.width), keys(place.height));
        let key_area = egui::Rect::from_min_size(min, size).shrink(unit * 0.06);
        let is_held = held.is_some_and(|(_, bits)| bits & (1 << bit) != 0);
        if let Some(key) = draw_mapped_key(&keymaps, ui, &device_keys, bit, key_area, unit, is_held)
        {
            picked = Some((bit, key));
        }
    }
    if let Some((bit, key)) = picked {
        app.set_key(keymaps.system().clone(), machine, bit, key);
    }
}

/// Draws a key of a device with its name and the steno key that it presses, with a dot if that is
/// not the one of the system, and returns another steno key, or none, if the user picks that from
/// its menu.
fn draw_mapped_key(
    keymaps: &SystemKeymaps,
    ui: &mut Ui,
    device_keys: &DeviceKeys,
    bit: usize,
    area: egui::Rect,
    unit: f32,
    lit: bool,
) -> Option<Option<LetterWithSide>> {
    let colors = palette(ui);
    let machine = device_keys.machine();
    let name = machine.key_name(bit)?;
    let current = device_keys.get(bit);
    let pressed = current.map(|key| key.to_string());
    let of_system = keymaps.system_keys(machine).get(bit);
    let instead = (of_system != current).then(|| {
        let key = of_system.map_or_else(|| "nothing".to_owned(), |key| key.to_string());
        format!(" instead of {key}")
    });
    let is_changed = instead.is_some();
    let instead = instead.unwrap_or_default();
    let label = format!(
        "{name} presses {}{instead}",
        pressed.as_deref().unwrap_or("nothing")
    );
    let key = ui.interact(area, ui.scope_id().with((machine, bit)), Sense::click());
    key.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let face = paint_key(ui, area, unit, f32::from(u8::from(lit)));
    let is_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&key));
    if key.hovered() || key.has_focus() || is_open {
        let outline = (1.5, colors.accent);
        let inside = egui::StrokeKind::Inside;
        ui.painter().rect_stroke(face, unit * 0.16, outline, inside);
    }
    let (weak, strong) = if lit {
        (colors.on_accent, colors.on_accent)
    } else {
        (colors.weak, ui.visuals().strong_text_color())
    };
    if is_changed {
        let dot = if lit { colors.on_accent } else { colors.accent };
        let center = face.right_top() + vec2(-unit * 0.17, unit * 0.17);
        ui.painter().circle_filled(center, unit * 0.08, dot);
    }
    ui.painter().text(
        face.min + vec2(unit * 0.1, unit * 0.04),
        Align2::LEFT_TOP,
        &name,
        FontId::proportional(unit * 0.24),
        weak,
    );
    ui.painter().text(
        face.center() + vec2(0.0, unit * 0.12),
        Align2::CENTER_CENTER,
        pressed.unwrap_or_default(),
        FontId::proportional(unit * 0.38),
        strong,
    );
    let mut picked = None;
    egui::Popup::menu(&key).show(|ui| {
        let gap = 4.0;
        ui.set_max_width(KEY_CHOICES * (KEY_CHOICE.x + gap) - gap);
        show_frames(ui);
        ui.spacing_mut().button_padding = vec2(6.0, 2.0);
        ui.spacing_mut().item_spacing = egui::Vec2::splat(gap);
        ui.weak(format!("{name} presses{instead}"));
        ui.horizontal_wrapped(|ui| {
            let steno_keys = keymaps.layout().keys.iter().copied().map(Some);
            for key in steno_keys.chain([None]) {
                let text = key.map_or_else(|| "Nothing".to_owned(), |key| key.to_string());
                if choice(ui, key == current, text).clicked() {
                    picked = Some(key).filter(|key| *key != current);
                    ui.close();
                }
            }
        });
    });
    picked
}

/// What the user asks for in the tab of the plugins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PluginsAction<'a> {
    /// Updates the plugin of a folder, or all.
    Update(Option<&'a Path>),
    /// Installs the plugin of a folder again.
    Reinstall(&'a Path),
    /// Uninstalls the plugin of a folder.
    Uninstall(&'a Path),
    /// Shows a folder in the file manager.
    Open(&'a PluginsDir),
    /// Reads the plugins again.
    Reload,
    /// Installs the plugin of the URL in the text field.
    Install,
}

/// Draws the plugins down to a height of the window. They scroll by themselves unless the window
/// does.
fn draw_plugins_tab(app: &mut App, ui: &mut Ui, bottom: f32, scrolls: bool) {
    let height = height_left(ui, bottom);
    let dirs = app.session.config().plugins_dirs();
    let installing = app.is_installing();
    let updating = app.is_updating();
    let plugins = app.session.plugins().to_vec();
    let errors = app.session.plugin_errors().to_vec();
    let mut draw = |ui: &mut Ui| {
        let action = draw_plugins(ui, &plugins, &errors, &dirs, installing);
        let install = draw_plugin_install(ui, &mut app.plugin_url, installing, updating);
        // The welcome tells it already.
        if !app.shows_welcome() {
            draw_install_error(app, ui);
        }
        if let Some(installed) = &app.installed {
            let what = capitalized(installed.done);
            ui.colored_label(palette(ui).good, format!("{what} {}", installed.name));
            if let Some(problem) = &installed.problem {
                draw_error(ui, problem);
            }
        }
        if !installing && !app.session.has_default_plugin() {
            draw_defaults_url(ui, &mut app.plugin_url);
        }
        let folder = draw_plugin_folders(ui, &dirs);
        install.or(action).or(folder)
    };
    let action = if scrolls {
        ScrollArea::vertical()
            .id_salt(LogTab::Plugins)
            .auto_shrink(false)
            .show(&mut fixed_area(ui, height), draw)
            .inner
    } else {
        ui.set_min_height(height);
        draw(ui)
    };
    match action {
        Some(PluginsAction::Update(dir)) => app.update_plugins(dir.map(folder_name)),
        Some(PluginsAction::Reinstall(dir)) => {
            app.reinstall_plugin(folder_name(dir), dir.to_owned());
        }
        Some(PluginsAction::Uninstall(dir)) => app.uninstalled_plugin = Some(dir.to_owned()),
        Some(PluginsAction::Open(dir)) => app.show_plugins_dir(dir),
        Some(PluginsAction::Reload) => app.reload_plugins(),
        Some(PluginsAction::Install) => app.install_plugin(),
        None => {}
    }
}

/// Returns the name of a folder, which is that of the plugin in it.
fn folder_name(dir: &Path) -> String {
    let name = dir.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Returns whether the plugin of a folder is in that of the user, which qlover can uninstall. It
/// can update it too if it is a git checkout.
fn is_of_user(plugin: &Path, dirs: &[PluginsDir]) -> bool {
    dirs.iter()
        .any(|dir| matches!(dir, PluginsDir::User(path) if plugin.parent() == Some(path.as_path())))
}

/// Draws the name of the plugin of a folder with its systems, and on the right the buttons to
/// update and uninstall it, if qlover can.
///
/// Returns what the user asks for, if anything.
fn draw_plugin_row<'a>(
    ui: &mut Ui,
    plugin: &'a Path,
    page: Option<&str>,
    systems: &str,
    dirs: &[PluginsDir],
    installing: bool,
) -> Option<PluginsAction<'a>> {
    let mut action = None;
    let row = ui.horizontal(|ui| {
        ui.set_min_height(ROW);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let is_of_user = is_of_user(plugin, dirs);
            if is_of_user {
                let uninstall = ui.add_enabled(!installing, egui::Button::new("×"));
                set_label(
                    ui,
                    &uninstall,
                    &format!("Uninstall {}", folder_name(plugin)),
                );
                let uninstall = uninstall
                    .on_hover_text("Uninstall…")
                    .on_disabled_hover_text(BUSY_WITH_PLUGINS);
                if uninstall.clicked() {
                    action = Some(PluginsAction::Uninstall(plugin));
                }
            }
            if is_of_user && plugin.join(".git").exists() {
                let reinstall = ui
                    .add_enabled(!installing, egui::Button::new("Reinstall…"))
                    .on_hover_text("Replace it with a new copy, if it does not update")
                    .on_disabled_hover_text(BUSY_WITH_PLUGINS);
                if reinstall.clicked() {
                    action = Some(PluginsAction::Reinstall(plugin));
                }
                let update = ui
                    .add_enabled(!installing, egui::Button::new("Update"))
                    .on_hover_text("As `qlover plugin update` does")
                    .on_disabled_hover_text(BUSY_WITH_PLUGINS);
                if update.clicked() {
                    action = Some(PluginsAction::Update(Some(plugin)));
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let name = folder_name(plugin);
                match page {
                    Some(page) => {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        draw_link(ui, name, page);
                    }
                    None => {
                        let name = RichText::new(name).strong();
                        LongText::new(ui, ("plugin", plugin), name).show(ui);
                    }
                }
                let systems = RichText::new(systems).weak();
                LongText::new(ui, ("systems", plugin), systems).show(ui);
            });
        });
    });
    let dir = plugin.display();
    row.response.on_hover_text(format!("Loaded from {dir}"));
    action
}

/// Draws the plugins with their systems, and those that are not valid with their errors. Plugins
/// that qlover can update have buttons for it, which are disabled while it installs or updates
/// some.
///
/// Returns what the user asks for, if anything.
pub(crate) fn draw_plugins<'a>(
    ui: &mut Ui,
    plugins: &'a [Arc<Plugin>],
    errors: &'a [Arc<ConfigError>],
    dirs: &'a [PluginsDir],
    installing: bool,
) -> Option<PluginsAction<'a>> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.set_min_height(ROW);
        ui.label(section_title(ui, "Installed"));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let reload = ui.button("Reload");
            if reload.on_hover_text("Read the plugins again").clicked() {
                action = Some(PluginsAction::Reload);
            }
            let has_user_dir = dirs
                .iter()
                .any(|dir| matches!(dir, PluginsDir::User(path) if path.is_dir()));
            let update = ui
                .add_enabled(has_user_dir && !installing, egui::Button::new("Update all"))
                .on_hover_text("Update the plugins in the default folder")
                .on_disabled_hover_text("No plugins to update, or busy with some");
            if update.clicked() {
                action = Some(PluginsAction::Update(None));
            }
        });
    });
    draw_section_line(ui);
    if plugins.is_empty() && errors.is_empty() {
        ui.weak("No plugins");
    }
    for error in errors {
        if let Some(dir) = error.plugin_dir() {
            action = draw_plugin_row(ui, dir, None, "", dirs, installing).or(action);
        }
        let error = anyhow::Chain::new(&**error);
        let error = error.map(ToString::to_string).collect::<Vec<_>>();
        draw_error(ui, &error.join(": "));
    }
    for plugin in plugins {
        let systems = plugin.system_names().collect::<Vec<_>>().join(", ");
        action =
            draw_plugin_row(ui, plugin.dir(), plugin.page(), &systems, dirs, installing).or(action);
    }
    action
}

/// Draws the folders that plugins are looked for in. Folders of the program show only if they
/// exist.
///
/// Returns what the user asks for, if anything.
pub(crate) fn draw_plugin_folders<'a>(
    ui: &mut Ui,
    dirs: &'a [PluginsDir],
) -> Option<PluginsAction<'a>> {
    let mut action = None;
    draw_section(ui, "Plugin folders");
    for (i, dir) in dirs.iter().enumerate() {
        let exists = dir.path().is_dir();
        let (origin, hint) = match dir {
            PluginsDir::Variable(_) => ("QLOVER_PLUGINS", "Set by the environment variable"),
            PluginsDir::User(_) => ("Default", "`qlover plugin install` puts plugins here"),
            PluginsDir::Program(_) if !exists => continue,
            PluginsDir::Program(_) => ("Built in", "Comes with Qlover"),
        };
        // Opening the one of the user creates it.
        let can_open = exists || matches!(dir, PluginsDir::User(_));
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let open = ui
                    .add_enabled(can_open, egui::Button::new("Open folder"))
                    .on_hover_text("Show it in the file manager")
                    .on_disabled_hover_text("It does not exist");
                if open.clicked() {
                    action = Some(PluginsAction::Open(dir));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(origin).on_hover_text(hint);
                    let path = RichText::new(dir.path().display().to_string()).weak();
                    LongText::new(ui, ("plugin folder", i), path).show(ui);
                });
            });
        });
    }
    action
}

/// Draws the text field and the button to install a plugin.
///
/// Returns what the user asks for, if anything.
fn draw_plugin_install(
    ui: &mut Ui,
    url: &mut String,
    installing: bool,
    updating: bool,
) -> Option<PluginsAction<'static>> {
    draw_section(ui, "Install a plugin");
    let ready = !installing && !url.trim().is_empty();
    let edit = TextEdit::singleline(url)
        .hint_text("URL of its git repository")
        .interactive(!installing);
    let asked = draw_field_row(ui, "Plugin URL", edit, |ui| {
        let text = if updating {
            "Updating…"
        } else if installing {
            "Installing…"
        } else {
            "Install"
        };
        let missing = if installing {
            BUSY_WITH_PLUGINS
        } else {
            "Enter a URL first"
        };
        ui.add_enabled(ready, egui::Button::new(text))
            .on_hover_text("As `qlover plugin install` does, into the default folder")
            .on_disabled_hover_text(missing)
            .clicked()
    });
    (asked.button || (ready && asked.enter)).then_some(PluginsAction::Install)
}

/// Draws the button that fills in the URL of the plugin with the systems that most users want.
fn draw_defaults_url(ui: &mut Ui, url: &mut String) {
    ui.horizontal_wrapped(|ui| {
        if ui.button(format!("Fill in {DEFAULT_PLUGIN}")).clicked() {
            *url = DEFAULT_PLUGIN_URL.to_owned();
        }
        ui.weak("English, Lapwing and Pinchord");
    });
}

/// Asks whether to remove the profile in use, over the rest of the window.
fn draw_profile_removal(app: &mut App, ctx: &egui::Context) {
    if !app.removing_profile {
        return;
    }
    let title = format!("Remove {}?", app.session.profile_name());
    let answer = confirm(ctx, "remove profile", &title, "Remove", |ui| {
        ui.label("Its settings are lost. Its dictionary files stay.");
    });
    match answer {
        Some(true) => app.remove_profile(),
        Some(false) => app.removing_profile = false,
        None => {}
    }
}

/// Draws the buttons that end a dialog or a form, at its right with the one that acts last. Returns
/// whether that one was clicked, and whether the other one was.
fn draw_answers(ui: &mut Ui, cancel: &str, act: impl FnOnce(&mut Ui) -> bool) -> (bool, bool) {
    let row = ui.horizontal(|ui| {
        let row = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let acts = act(ui);
            (acts, ui.button(cancel).clicked())
        });
        row.inner
    });
    row.inner
}

/// Asks in a dialog over the rest of the window whether to do what cannot be undone. Returns the
/// answer once there is one.
fn confirm(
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
        let closes = draw_window_heading(ui, title);
        contents(ui);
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

/// Asks whether to give up the changes of a keymap, over the rest of the window.
fn draw_keymap_reset(app: &mut App, ctx: &egui::Context) {
    let Some(machine) = app.resetting_keymap else {
        return;
    };
    let title = format!("Reset the {} keymap?", machine.label());
    let system = app.shown_keymaps().system();
    let lost = format!("Your changes are lost, in every profile with the system {system}.");
    let answer = confirm(ctx, "reset keymap", &title, "Reset", |ui| {
        ui.label(lost);
    });
    match answer {
        Some(true) => app.reset_keymap(machine),
        Some(false) => app.resetting_keymap = None,
        None => {}
    }
}

/// Asks whether to replace a plugin that is there already with a new copy.
fn draw_plugin_replacement(app: &mut App, ctx: &egui::Context) {
    let Some(dir) = app.replaced_plugin.as_ref().map(|plugin| &plugin.dir) else {
        return;
    };
    let title = format!("Replace {}?", folder_name(dir));
    let answer = confirm(ctx, "replace plugin", &title, "Replace", |ui| {
        ui.label("A new copy replaces the one there, and changes in its folder are lost:");
        ui.weak(dir.display().to_string());
    });
    match answer {
        Some(true) => app.replace_plugin(),
        Some(false) => app.replaced_plugin = None,
        None => {}
    }
}

/// Asks whether to uninstall a plugin.
fn draw_plugin_removal(app: &mut App, ctx: &egui::Context) {
    let Some(dir) = &app.uninstalled_plugin else {
        return;
    };
    let title = format!("Uninstall {}?", folder_name(dir));
    let answer = confirm(ctx, "uninstall plugin", &title, "Uninstall", |ui| {
        if app.session.has_system_in(dir) {
            let system = app.session.system_name();
            ui.label(format!("The system in use, {system}, comes from it."));
        }
        ui.label("Its folder is deleted, and changes in it are lost:");
        ui.weak(dir.display().to_string());
    });
    match answer {
        Some(true) => app.uninstall_plugin(),
        Some(false) => app.uninstalled_plugin = None,
        None => {}
    }
}

/// Position of the profile that the user drags to another place.
struct DraggedProfile(usize);

/// Draws the choice of the profile, and the controls to add one, rename it in its place, make it
/// the default, clone and remove it.
fn draw_profiles(app: &mut App, ui: &mut Ui) {
    draw_heading(ui, |ui| {
        ui.label(card_title(ui, "Profiles"));
    });
    ui.spacing_mut().interact_size.y = ROW;
    let mut named = app.named_profile.take();
    let mut finished = None;
    let loads = app.loading().is_some();
    let config = app.session.config();
    let current = app.session.profile_name();
    let shown = app.shown_profile();
    let mut switch = None;
    let mut moved = None;
    let (mut add_new, mut add_copy) = (false, false);
    let names = config.profile_names();
    let mut buttons = Vec::new();
    let default = config.profile_name(None);
    let (mut save, mut remove) = (false, false);
    ui.spacing_mut().item_spacing.y = DENSE_GAP;
    for (i, name) in names.iter().enumerate() {
        let is_named = |p: &&mut NamedProfile| match &p.profile {
            ProfileToName::Old(old) => old == name,
            ProfileToName::New { .. } => false,
        };
        if let Some(profile) = named.as_mut().filter(is_named) {
            let (field, end) = draw_named_profile(ui, profile, loads);
            finished = finished.or(end);
            buttons.push(field);
            continue;
        }
        let is_shown = *name == shown;
        let size = vec2(ui.available_width(), ROW);
        let layout = Layout::left_to_right(Align::Center);
        let button = ui.allocate_ui_with_layout(size, layout, |ui| {
            draw_profile_button(ui, i, profile_label(app, name), is_shown)
        });
        let button = button.inner;
        if button.clicked() && *name != current {
            switch = Some((*name).to_owned());
        }
        // The first click may have started to switch to the profile, which blocks the second.
        let twice = loads
            && ui.input(|i| {
                let at = i.pointer.interact_pos();
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary)
                    && at.is_some_and(|at| button.rect.contains(at))
            });
        let by_key =
            button.has_focus() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F2));
        if twice || by_key || button.double_clicked() || button.secondary_clicked() {
            named = Some(NamedProfile {
                profile: ProfileToName::Old((*name).to_owned()),
                typed: (*name).to_owned(),
                takes_focus: true,
            });
        }
        if button.has_focus() {
            let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::ALT, key));
            if pressed(Key::ArrowUp) {
                moved = i.checked_sub(1).map(|to| (i, to));
            } else if pressed(Key::ArrowDown) && i + 1 < names.len() {
                moved = Some((i, i + 1));
            }
        }
        buttons.push(button);
    }
    moved = moved.or(profile_dropped(ui, &buttons));
    let is_new = |p: &&mut NamedProfile| matches!(p.profile, ProfileToName::New { .. });
    let new = named.as_mut().filter(is_new);
    let names_new = new.is_some();
    if let Some(profile) = new {
        finished = finished.or(draw_named_profile(ui, profile, loads).1);
    }
    ui.add_space(6.0);
    // The new profile takes its name before anything else happens to the profiles.
    ui.add_enabled_ui(!names_new, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding.x *= 0.6;
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let text = |text| RichText::new(text).size(13.0);
            add_new = ui
                .button(text("+ New…").color(palette(ui).accent))
                .on_hover_text("Add a profile with the default settings")
                .on_disabled_hover_text(NAME_FIRST)
                .clicked();
            add_copy = ui
                .button(text("Clone…"))
                .on_hover_text(format!("Add a clone of {shown}"))
                .on_disabled_hover_text(NAME_FIRST)
                .clicked();
            remove = ui
                .add_enabled(names.len() > 1, egui::Button::new(text("Remove…")))
                .on_hover_text(format!("Remove {shown}"))
                .on_disabled_hover_text(if names_new {
                    NAME_FIRST
                } else {
                    "The only profile stays"
                })
                .clicked();
            save = ui
                .add_enabled(shown != default, egui::Button::new(text("Make default")))
                .on_hover_text(format!("Start Qlover with {shown}"))
                .on_disabled_hover_text(if names_new {
                    NAME_FIRST.to_owned()
                } else {
                    format!("Already the default: {shown}")
                })
                .clicked();
        });
    });
    let moved = moved.filter(|(from, to)| from != to && *from < names.len());
    let moved = moved.map(|(from, to)| (names[from].to_owned(), to));
    if let Some((name, to)) = moved {
        app.move_profile(&name, to);
        ui.memory_mut(|m| m.request_focus(buttons[to].id));
    }
    if save {
        app.save_default_profile();
    }
    if remove {
        app.removing_profile = true;
    }
    // It comes before a switch, whose result would replace the session without the change.
    if let (Some(profile), Some(end)) = (&mut named, finished) {
        let typed = profile.typed.trim();
        let retries = end == NamingEnd::Enter;
        let done = match &profile.profile {
            _ if end == NamingEnd::Cancel => true,
            ProfileToName::Old(name) if typed == name => true,
            ProfileToName::Old(name) => app.rename_profile(name, typed) || !retries,
            ProfileToName::New { .. } if typed.is_empty() => true,
            ProfileToName::New { copy } => {
                app.add_profile(typed, *copy, retries);
                false
            }
        };
        // A name that is taken can be corrected.
        profile.takes_focus = true;
        if done {
            named = None;
        }
    }
    app.named_profile = named;
    if let Some(name) = switch {
        app.switch_profile(&name);
    }
    if add_new || add_copy {
        app.ask_new_profile(add_copy);
    }
}

/// How the user ends naming a profile in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NamingEnd {
    /// By enter.
    Enter,
    /// By going elsewhere, which takes the name as enter does.
    Leave,
    /// By escape, or as the list went out of sight.
    Cancel,
}

/// Draws the text field in the place of a profile that the user names, which waits while the
/// session changes in another thread. Returns it with how the user ends it, if so.
fn draw_named_profile(
    ui: &mut Ui,
    profile: &mut NamedProfile,
    loads: bool,
) -> (egui::Response, Option<NamingEnd>) {
    let edit = TextEdit::singleline(&mut profile.typed).hint_text("Profile name");
    let (margin, width) = (field_margin(ui), ui.available_width());
    let field = framed_field(ui, "named profile", edit, margin, width);
    set_label(ui, &field, "Profile name");
    let field = field.on_hover_text("Profile name");
    if loads {
        // It cannot have the focus yet.
        profile.takes_focus = true;
        return (field, None);
    }
    if std::mem::take(&mut profile.takes_focus) {
        focus_field(ui, &field, &profile.typed);
        return (field, None);
    }
    let end = if entered(ui, &field) {
        Some(NamingEnd::Enter)
    } else if field.lost_focus() && !ui.input(|i| i.key_pressed(Key::Escape)) {
        Some(NamingEnd::Leave)
    } else {
        (!field.has_focus()).then_some(NamingEnd::Cancel)
    };
    (field, end)
}

/// Draws the choice of a profile by its index, which follows the pointer while it is dragged.
fn draw_profile_button(ui: &mut Ui, index: usize, label: String, selected: bool) -> egui::Response {
    let new = |label: String| Radio {
        sense: Sense::click_and_drag(),
        // The focus stays at its place in the list, whichever is selected.
        id: Some(Id::unique(("profile", index))),
        ..Radio::new(selected, label)
    };
    let button = ui.add(new(label.clone()));
    button.dnd_set_drag_payload(DraggedProfile(index));
    if button.dragged()
        && let Some((at, from)) =
            ui.input(|i| Some((i.pointer.interact_pos()?, i.pointer.press_origin()?)))
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        egui::Area::new(Id::unique("dragged profile"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .fixed_pos(button.rect.min + (at - from))
            .show(ui.ctx(), |ui| ui.add(Radio::new(selected, label)));
    }
    button.on_hover_text(
        "Double-click it or press F2 to rename it; drag it, or press Alt and up or down, to move it",
    )
}

/// Marks the profile whose place the dragged one would take, which is the nearest to the pointer.
/// Returns the places to move it from and to once it is dropped.
fn profile_dropped(ui: &Ui, buttons: &[egui::Response]) -> Option<(usize, usize)> {
    let from = egui::DragAndDrop::payload::<DraggedProfile>(ui.ctx())?.0;
    let at = ui.input(|i| i.pointer.interact_pos())?;
    let distance = |i: &usize| (buttons[*i].rect.center().y - at.y).abs();
    let to = (0..buttons.len()).min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    if to != from {
        let stroke = (2.0, palette(ui).accent);
        let rect = buttons[to].rect;
        ui.painter()
            .rect_stroke(rect, 4.0, stroke, egui::StrokeKind::Outside);
    }
    ui.input(|i| i.pointer.any_released()).then_some((from, to))
}

/// Draws a setting with the control to change it.
fn draw_setting(app: &mut App, ui: &mut Ui, setting: Setting) {
    let setting = app.shown_setting(setting);
    match setting {
        Setting::System(_) => {
            let systems = app.session.systems().into_iter();
            let choices = systems.map(Setting::System).collect::<Vec<_>>();
            draw_choices(app, ui, setting, &choices);
        }
        Setting::PloverHid(_) | Setting::GeminiPr(_) | Setting::Keyboard(_) => {
            ui.vertical(|ui| draw_devices(app, ui));
        }
        Setting::KeyboardLayout(ref layout) => {
            draw_list(app, ui, &setting, setting.label().into(), || {
                let layouts = Setting::keyboard_layouts(layout.as_deref());
                layouts.into_iter().map(Setting::KeyboardLayout).collect()
            })
        }
        // It heads the card of the board.
        Setting::Board(_) => {
            let title = card_title(ui, setting.label());
            draw_list(app, ui, &setting, title, || {
                BoardShape::ALL.map(Setting::Board).to_vec()
            });
        }
        Setting::ChordMode(_) => {
            draw_choices(app, ui, setting, &ChordMode::ALL.map(Setting::ChordMode));
        }
        Setting::SpacePlacement(_) => {
            let choices = SpacePlacement::ALL.map(Setting::SpacePlacement);
            draw_choices(app, ui, setting, &choices);
        }
        Setting::StartCapitalized(on) => {
            draw_switch(app, ui, setting, on, Setting::StartCapitalized)
        }
        Setting::StartAttached(on) => draw_switch(app, ui, setting, on, Setting::StartAttached),
        Setting::DoubleTapRepeat(on) => draw_switch(app, ui, setting, on, Setting::DoubleTapRepeat),
        Setting::RepeatDelayMs(n) => draw_number(app, ui, setting, n, Setting::RepeatDelayMs),
        Setting::RepeatIntervalMs(n) => draw_number(app, ui, setting, n, Setting::RepeatIntervalMs),
        Setting::KeyDelayMs(n) => draw_number(app, ui, setting, n, Setting::KeyDelayMs),
        Setting::UndoLevels(n) => draw_number(app, ui, setting, n, Setting::UndoLevels),
        Setting::LogStrokes(on) => draw_switch(app, ui, setting, on, Setting::LogStrokes),
        Setting::LogTranslations(on) => draw_switch(app, ui, setting, on, Setting::LogTranslations),
    }
}

/// Draws where the log of strokes and translations is.
fn draw_log_path(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let open = ui.button("Open folder");
            if open.on_hover_text("Show it in the file manager").clicked() {
                app.show_log_dir();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label("Both go to");
                let path = app.session.log_path().display().to_string();
                LongText::new(ui, "log file", RichText::new(path).weak()).show(ui);
            });
        });
    });
}

/// Returns the value of a setting as it shows, which starts with a capital letter unless it is a
/// name.
pub(crate) fn value_label(value: &Setting) -> String {
    match value {
        Setting::System(_) | Setting::KeyboardLayout(Some(_)) => value.to_string(),
        Setting::ChordMode(ChordMode::Arpeggiate) => "Arpeggiate (ordinary keyboards)".to_owned(),
        _ => capitalized(&value.to_string()),
    }
}

/// Draws the values that a setting can take, on more lines if one is too short.
fn draw_choices(app: &mut App, ui: &mut Ui, setting: Setting, choices: &[Setting]) {
    ui.label(setting.label());
    ui.horizontal_wrapped(|ui| {
        for value in choices {
            let selected = *value == setting;
            let mut choice = ui.add(Radio::new(selected, value_label(value)));
            if matches!(value, Setting::ChordMode(ChordMode::Arpeggiate)) {
                choice = choice.on_hover_text("Press keys one by one, and space to end the stroke");
            }
            if choice.clicked() && !selected {
                app.set(value.clone());
            }
        }
    });
}

/// Draws a list that drops down with the values that a setting can take, for those with many.
///
/// The values are read only while it is open.
fn draw_list(
    app: &mut App,
    ui: &mut Ui,
    setting: &Setting,
    label: RichText,
    choices: impl FnOnce() -> Vec<Setting>,
) {
    let label = ui.label(label);
    let mut picked = setting.clone();
    egui::ComboBox::from_id_salt(setting.key())
        .selected_text(value_label(setting))
        .truncate()
        .show_ui(ui, |ui| {
            draw_items(ui, |ui, items| {
                for choice in choices() {
                    if items.draw(ui, choice == *setting, value_label(&choice)) {
                        picked = choice;
                    }
                }
            });
        })
        .response
        .labelled_by(label.id)
        .on_hover_text(value_label(setting));
    if picked != *setting {
        app.set(picked);
    }
}

/// Draws the checkbox of a setting.
fn draw_switch(
    app: &mut App,
    ui: &mut Ui,
    setting: Setting,
    mut on: bool,
    make: impl Fn(bool) -> Setting,
) {
    if ui.checkbox(&mut on, setting.label()).changed() {
        app.set(make(on));
    }
}

/// Draws the number of a setting, which is saved once the user is done dragging or typing it.
fn draw_number<N: egui::emath::Numeric>(
    app: &mut App,
    ui: &mut Ui,
    setting: Setting,
    saved: N,
    make: impl Fn(N) -> Setting,
) {
    let id = ui.scope_id().with(setting.key());
    let mut n = ui
        .data(|d| d.get_temp::<f64>(id))
        .map_or(saved, N::from_f64);
    let label = ui.label(setting.label());
    let field = ui
        .add(egui::DragValue::new(&mut n).range(N::MIN..=N::from_f64(100_000.0)))
        .labelled_by(label.id);
    if field.has_focus() {
        let radius = ui.visuals().widgets.active.corner_radius;
        let inside = egui::StrokeKind::Inside;
        ui.painter()
            .rect_stroke(field.rect, radius, focus_stroke(ui), inside);
    }
    if field.dragged() || field.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, n.to_f64()));
        return;
    }
    ui.data_mut(|d| d.remove_temp::<f64>(id));
    if n != saved {
        app.set(make(n));
    }
}

/// Returns whether enter was pressed in a text field.
fn entered(ui: &Ui, field: &egui::Response) -> bool {
    field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// Draws the dictionaries down to a height of the window, and the controls to add one. They scroll
/// by themselves unless the window does.
fn draw_dictionaries(app: &mut App, ui: &mut Ui, bottom: f32, scrolls: bool) {
    let height = height_left(ui, bottom);
    let draw = |app: &mut App, ui: &mut Ui| {
        ui.weak("The first one with the longest outline wins");
        draw_dictionary_list(app, ui);
        draw_new_dictionary(app, ui);
    };
    if !scrolls {
        ui.set_min_height(height);
        draw(app, ui);
        return;
    }
    let mut child = fixed_area(ui, height);
    ScrollArea::vertical()
        .id_salt(LogTab::Dictionaries)
        .auto_shrink(false)
        .show(&mut child, |ui| draw(app, ui));
}

/// Row that the user drags in a list.
#[derive(Debug, Clone, Copy, Default)]
struct Drag {
    /// Distance from the top of the row to where the pointer holds it.
    grip: f32,
    /// Position of the row in the list, in rows.
    position: f32,
}

/// Returns the position of a row while the user drags one over another.
fn position_during_drag(row: usize, from: usize, to: usize) -> usize {
    if from < row && row <= to {
        row - 1
    } else if to <= row && row < from {
        row + 1
    } else {
        row
    }
}

/// Draws the dictionaries, which the user drags to change their order.
fn draw_dictionary_list(app: &mut App, ui: &mut Ui) {
    let names = app.session.dictionaries().iter();
    let names = names
        .map(|d| app.session.config().source_name(&d.source))
        .collect::<Vec<_>>();
    if names.is_empty() {
        ui.weak("No dictionaries");
        return;
    }
    let list = ui.scope_id();
    let ids = names
        .iter()
        .map(|name| list.with(("row", name)))
        .collect::<Vec<_>>();
    let height = DICTIONARY_ROW + ROW_GAP;
    let last = names.len() - 1;
    let size = vec2(ui.available_width(), height * names.len() as f32);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());

    let mut action = None;
    let ctx = ui.ctx().clone();
    let held = |id: Option<egui::Id>| ids.iter().position(|row| Some(*row) == id);
    let mut dragged = None;
    if let Some(from) = held(ctx.dragged_id())
        && let (Some(pointer), Some(origin)) =
            ctx.input(|i| (i.pointer.interact_pos(), i.pointer.press_origin()))
    {
        let grip = ctx.data(|d| d.get_temp::<Drag>(list)).map_or_else(
            || origin.y - area.top() - height * from as f32,
            |drag| drag.grip,
        );
        let position = ((pointer.y - grip - area.top()) / height).clamp(0.0, last as f32);
        ctx.data_mut(|d| d.insert_temp(list, Drag { grip, position }));
        dragged = Some((from, position));
    } else if let Some(drag) = ctx.data_mut(|d| d.remove_temp::<Drag>(list))
        && let Some(from) = held(ctx.drag_stopped_id())
    {
        dragged = Some((from, drag.position));
        let to = drag.position.round() as usize;
        action = (from != to).then_some(DictionaryAction::Move(from, to));
    }

    // The dragged row is drawn last, over the others.
    let from = dragged.map(|(from, _)| from);
    let rows = (0..names.len()).filter(|i| Some(*i) != from).chain(from);
    for i in rows {
        let position = match dragged {
            Some((from, position)) if from == i => {
                ctx.animate_value_with_time(ids[i].with("slide"), position, 0.0)
            }
            _ => {
                let to = dragged.map_or(i, |(from, position)| {
                    position_during_drag(i, from, position.round() as usize)
                });
                ctx.animate_value_with_time(ids[i].with("slide"), to as f32, ROW_SLIDE)
            }
        };
        let top = area.top() + height * position;
        let row =
            egui::Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), DICTIONARY_ROW));
        // Scrolling moves the rows under the pointer, so it waits until the user drags one out.
        if from == Some(i)
            && let Some(pointer) = ctx.pointer_interact_pos()
            && !ui.clip_rect().y_range().contains(pointer.y)
        {
            ui.scroll_to_rect(row, None);
        }
        let builder = egui::UiBuilder::new().max_rect(row).id_salt(&names[i]);
        // A scope would have what is below the list follow the row drawn last.
        let mut child = ui.new_child(builder);
        let asked = draw_dictionary(app, &mut child, i, (list, &ids), from == Some(i));
        action = action.or(asked);
    }
    if let Some(action) = action {
        app.change_dictionaries(action);
    }
}

/// Returns what tells where a dictionary of the system in use is, or `None` for others.
fn file_hint(app: &App, source: &DictionarySource) -> Option<String> {
    if let DictionarySource::File(path) = source {
        return (*source != EMPTY).then(|| path.display().to_string());
    }
    let path = app.session.system_path(source)?;
    let (name, system) = (app.session.short_name(source), app.session.system_name());
    Some(format!("{name} of {system}\n{}", path.display()))
}

/// Draws the row of a dictionary, which has an [`Id`] among those of the list.
///
/// Returns the change that the user asks for by its buttons or by the keys, if any.
fn draw_dictionary(
    app: &mut App,
    ui: &mut Ui,
    index: usize,
    (list, ids): (egui::Id, &[egui::Id]),
    dragged: bool,
) -> Option<DictionaryAction> {
    let colors = palette(ui);
    let last = ids.len() - 1;
    let dictionary = &app.session.dictionaries()[index];
    let (source, mut enabled) = (dictionary.source.clone(), dictionary.enabled);
    let name = app.session.short_name(&source);
    let area = ui.max_rect();
    let row = ui.interact(area, ids[index], Sense::click_and_drag());
    let grabbed = row.clicked() || row.drag_started() || row.secondary_clicked();
    if grabbed {
        row.request_focus();
    }
    let came = focus_came(ui, list, &row);
    if came || grabbed {
        app.selected_dictionary = Some(source.clone());
    }
    if came && !grabbed {
        row.scroll_to_me(None);
    }
    let selected = app.selected_dictionary.as_ref() == Some(&source);
    row.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, selected, &name)
    });

    let mut action = None;
    let has_menu = row.context_menu_opened();
    let had_menu = ui.data_mut(|d| {
        let id = row.id.with("menu");
        std::mem::replace(d.get_temp_mut_or(id, false), has_menu)
    });
    if had_menu && !has_menu && !ui.input(|i| i.pointer.any_click()) {
        // The keys closed the menu, and go on with the row.
        row.request_focus();
    }
    // The open menu takes the keys.
    if row.has_focus() && !has_menu {
        let arrows = egui::EventFilter {
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(row.id, arrows));
        // The row that gets the focus next is not to see the same key.
        let pressed = |modifiers, key| ui.input_mut(|i| i.consume_key(modifiers, key));
        let above = index.checked_sub(1);
        let below = (index < last).then_some(index + 1);
        for (key, next) in [(Key::ArrowUp, above), (Key::ArrowDown, below)] {
            if pressed(Modifiers::ALT, key) {
                action = next.map(|next| DictionaryAction::Move(index, next));
            } else if pressed(Modifiers::NONE, key)
                && let Some(next) = next
            {
                ui.memory_mut(|m| m.request_focus(ids[next]));
                ui.ctx().request_repaint();
            }
        }
        if pressed(Modifiers::NONE, Key::Space) {
            action = Some(DictionaryAction::Enable(index, !enabled));
        } else if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace)
        {
            action = Some(DictionaryAction::Remove(index));
        }
    }

    if dragged {
        ui.painter().rect_filled(area, 6.0, colors.key);
    }
    if selected {
        let fill = ui.visuals().selection.bg_fill;
        ui.painter().rect_filled(area, 6.0, fill);
    } else if row.hovered() {
        ui.painter().rect_filled(area, 6.0, colors.key);
    }
    let cursor = if dragged {
        egui::CursorIcon::Grabbing
    } else {
        egui::CursorIcon::Grab
    };
    let row = row.on_hover_and_drag_cursor(cursor);
    row.context_menu(|ui| {
        let picked = draw_dictionary_menu(app, ui, index);
        if picked.is_some() {
            // A key only closes the innermost menu by itself, if any.
            egui::Popup::close_all(ui.ctx());
        }
        action = action.take().or(picked);
    });

    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let height = std::mem::replace(&mut ui.spacing_mut().interact_size.y, ROW);
        ui.add_space(4.0);
        let remove = ui.button("×");
        set_label(ui, &remove, &format!("Remove {name}"));
        if remove.on_hover_text("Remove, keeping the file").clicked() {
            action = Some(DictionaryAction::Remove(index));
        }
        action = action.take().or(draw_replacements(app, ui, index));
        let view = ui.button("View");
        if view.on_hover_text("List its entries").clicked() {
            action = Some(DictionaryAction::View(index));
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            // A checkbox without a label is as wide as it is high.
            ui.spacing_mut().interact_size.y = height;
            ui.add_space(4.0);
            let check = ui.checkbox(&mut enabled, "");
            if check.changed() {
                action = Some(DictionaryAction::Enable(index, enabled));
            }
            let text = if source == EMPTY {
                RichText::new("Empty").color(colors.weak)
            } else {
                RichText::new(&name)
            };
            let is_read_only = source.writable().is_none();
            let lock = if is_read_only {
                LOCK_WIDTH + ui.spacing().item_spacing.x
            } else {
                0.0
            };
            // Clicks and drags are for the row.
            let label = LongText {
                width: ui.available_width() - lock,
                selectable: false,
                group: Some("dictionaries"),
                hint: file_hint(app, &source),
                ..LongText::new(ui, ("dictionary", ids[index]), text)
            };
            check.labelled_by(label.show(ui).id);
            if is_read_only {
                let lock = egui::Label::new(RichText::new("🔒").color(colors.weak));
                let lock = ui.add(lock.selectable(false));
                ui.ctx()
                    .accesskit_node_builder(lock.id, |node| node.set_value("Read-only"));
                lock.on_hover_text(READ_ONLY);
            }
            // The name of a file elsewhere is its path.
            if let DictionarySource::File(path) = &source
                && let Some(dir) = path.parent()
                && dir.starts_with(app.session.config().dir())
            {
                let dir = RichText::new(dir.display().to_string()).color(colors.weak);
                LongText {
                    selectable: false,
                    from_end: true,
                    hint: file_hint(app, &source),
                    ..LongText::new(ui, ("folder", ids[index]), dir)
                }
                .show(ui);
            }
        });
    });
    action
}

/// Draws the dictionaries that can take a place in the list, and returns the one that the user
/// picks, or `Some(None)` for a file to ask for.
fn draw_candidates(app: &App, ui: &mut Ui) -> Option<Option<String>> {
    let mut picked = None;
    draw_items(ui, |ui, items| {
        let builtins = app.session.unused_builtins();
        let any = !builtins.is_empty();
        for name in builtins {
            if items.draw(ui, false, app.short_name(&name)) {
                picked = Some(Some(name));
            }
        }
        if any {
            ui.separator();
        }
        if items.draw(ui, false, "Open…") {
            picked = Some(None);
        }
    });
    picked
}

/// Draws the list that drops down to put another dictionary in the place of one, and returns what
/// the user asks for.
fn draw_replacements(app: &App, ui: &mut Ui, index: usize) -> Option<DictionaryAction> {
    let list = egui::ComboBox::from_id_salt("replacement")
        .width(0.0)
        .show_ui(ui, |ui| draw_candidates(app, ui));
    let hint = "Put another dictionary in its place";
    list.response.on_hover_text(hint);
    Some(replacement(index, list.inner??))
}

/// Returns the action that puts a dictionary, or a file to ask for, in the place of another one.
fn replacement(index: usize, picked: Option<String>) -> DictionaryAction {
    match picked {
        Some(name) => DictionaryAction::Replace(index, name),
        None => DictionaryAction::ReplaceWithFile(index),
    }
}

/// Draws the menu of a dictionary that a right click opens, and returns what the user asks for.
fn draw_dictionary_menu(app: &App, ui: &mut Ui, index: usize) -> Option<DictionaryAction> {
    let last = app.session.dictionaries().len() - 1;
    let enabled = app.session.dictionaries()[index].enabled;
    let mut action = None;
    for (label, at) in [("Insert above", index), ("Insert below", index + 1)] {
        let menu = ui.menu_button(label, |ui| draw_candidates(app, ui));
        if let Some(picked) = menu.inner.flatten() {
            action = Some(match picked {
                Some(name) => DictionaryAction::Insert(at, name),
                None => DictionaryAction::InsertFile(at),
            });
        }
    }
    let menu = ui.menu_button("Change to", |ui| draw_candidates(app, ui));
    if let Some(picked) = menu.inner.flatten() {
        action = Some(replacement(index, picked));
    }
    ui.separator();
    let mut command = |ui: &mut Ui, possible, label, asked| {
        let button = ui.add_enabled(possible, egui::Button::new(label));
        // Only the moves are ever disabled.
        if button
            .on_disabled_hover_text("It is at the end already")
            .clicked()
        {
            action = Some(asked);
        }
    };
    command(ui, true, "View entries", DictionaryAction::View(index));
    let toggle = if enabled { "Disable" } else { "Enable" };
    command(ui, true, toggle, DictionaryAction::Enable(index, !enabled));
    let above = DictionaryAction::Move(index, index.saturating_sub(1));
    command(ui, index > 0, "Move up", above);
    let below = DictionaryAction::Move(index, index + 1);
    command(ui, index < last, "Move down", below);
    ui.separator();
    command(ui, true, "Remove", DictionaryAction::Remove(index));
    action
}

/// Draws a link to a web page, which shows its address under the pointer.
///
/// It is underlined at all times, where egui does so only under the pointer.
fn draw_link(ui: &mut Ui, text: impl Into<String>, page: &str) {
    let color = ui.visuals().hyperlink_color;
    let text = RichText::new(text).color(color).underline();
    ui.hyperlink_to(text, page).on_hover_text(page);
}

/// Returns what the button to undo is about, for where nothing else tells it.
fn last_edit(app: &App) -> String {
    match app.next_edit(false) {
        Some(edit) => format!("Last edit: {edit}"),
        None => "No dictionary edits to undo".to_owned(),
    }
}

/// Draws the buttons that undo the last change of the dictionaries or their entries and do it
/// again, in a row from the right or from the left.
fn draw_undo_buttons(app: &mut App, ui: &mut Ui, from_right: bool) {
    let mut buttons = [
        ("Undo", UNDO_SHORTCUT, false),
        ("Redo", REDO_SHORTCUT, true),
    ];
    if from_right {
        buttons.reverse();
    }
    for (label, shortcut, redo) in buttons {
        let edit = app.next_edit(redo);
        let shortcut = ui.ctx().format_shortcut(&shortcut);
        let hint = format!("{label} ({shortcut}): {}", edit.unwrap_or_default());
        let button = ui
            .add_enabled(edit.is_some(), egui::Button::new(label))
            .on_hover_text(hint)
            .on_disabled_hover_text(format!("Nothing to {}", label.to_lowercase()));
        if button.clicked() {
            app.edit_again(redo);
        }
    }
}

/// Draws the buttons that add a dictionary or undo a change of them, and the field to add one.
fn draw_new_dictionary(app: &mut App, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        if ui.button("Add translation…").clicked() {
            app.ask_add_translation();
        }
        ui.menu_button("Add builtin", |ui| {
            let unused = app.session.unused_builtins();
            if unused.is_empty() {
                ui.weak("The profile has all of them");
            }
            draw_items(ui, |ui, items| {
                for name in unused {
                    if items.draw(ui, false, app.short_name(&name)) {
                        app.add_dictionary(&name);
                    }
                }
            });
        });
        let open = ui.button("Open…");
        if open.on_hover_text("Pick dictionary files").clicked() {
            app.open_dictionaries();
        }
        draw_undo_buttons(app, ui, false);
    });
    let named = !app.new_dictionary.trim().is_empty();
    let edit = TextEdit::singleline(&mut app.new_dictionary).hint_text("Path, or drop files here");
    let asked = draw_field_row(ui, "Dictionary path", edit, |ui| {
        ui.add_enabled(named, egui::Button::new("Add"))
            .on_disabled_hover_text("Enter a path first")
            .clicked()
    });
    if asked.button || (named && asked.enter) {
        let path = app.new_dictionary.clone();
        if app.add_dictionary(&path) {
            app.new_dictionary.clear();
        }
    }
}

/// How the user answers a text field with a button.
struct FieldAnswer {
    /// Whether the button was clicked.
    button: bool,
    /// Whether enter was pressed in the field.
    enter: bool,
}

/// Draws a text field, whose name shows under the pointer, with its buttons at the right. They are
/// drawn from the right, and tell whether the one that takes the text was clicked.
fn draw_field_row(
    ui: &mut Ui,
    name: &str,
    edit: TextEdit<'_>,
    buttons: impl FnOnce(&mut Ui) -> bool,
) -> FieldAnswer {
    let row = ui.horizontal(|ui| {
        let row = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = buttons(ui);
            let row = ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let (margin, width) = (field_margin(ui), ui.available_width());
                let field = framed_field(ui, name, edit, margin, width);
                set_label(ui, &field, name);
                let enter = entered(ui, &field);
                field.on_hover_text(name);
                FieldAnswer { button, enter }
            });
            row.inner
        });
        row.inner
    });
    row.inner
}

/// Undoes or redoes changes of the dictionaries by the keys, unless they are for a text field or
/// an open window.
fn take_undo_keys(app: &mut App, ctx: &egui::Context) {
    let focus = ctx.memory(|m| m.focused());
    let types = focus.is_some_and(|id| egui::text_edit::TextEditState::load(ctx, id).is_some());
    if types || app.window.is_some() {
        return;
    }
    // The shortcut to undo also matches with shift.
    if ctx.input_mut(|i| i.consume_shortcut(&REDO_SHORTCUT)) {
        app.edit_again(true);
    } else if ctx.input_mut(|i| i.consume_shortcut(&UNDO_SHORTCUT)) {
        app.edit_again(false);
    }
}

/// Draws a text field of a window with its label.
fn field(ui: &mut Ui, label: &str, text: &mut String) -> egui::Response {
    let name = ui.label(label);
    let (margin, width) = (field_margin(ui), ui.available_width());
    let id = format!("{label} in {:?}", ui.layer_id());
    framed_field(ui, &id, TextEdit::singleline(text), margin, width).labelled_by(name.id)
}

/// Gives a text field the keyboard focus with its text selected, so that typing replaces it.
fn focus_field(ui: &Ui, field: &egui::Response, text: &str) {
    field.request_focus();
    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), field.id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::select_all_str(text)));
    state.store(ui.ctx(), field.id);
}

/// Draws the fields of a text and an outline, one of which may take the focus, with what they map
/// to. Returns whether enter was pressed in one, and which one has the focus.
fn draw_entry_fields(
    app: &mut App,
    ui: &mut Ui,
    outline: &mut String,
    text: &mut String,
    takes_focus: bool,
) -> (bool, Option<EntryField>) {
    // While a window is open over an entry being changed, the engine describes that of the window.
    let (outline_info, text_info) = match app.window {
        Some(_) => ("", ""),
        None => (&*app.entry_info.0, &*app.entry_info.1),
    };
    let text_field = field(ui, "Text", text);
    ui.weak(text_info);
    let outline_field = field(ui, "Outline", outline);
    ui.weak(outline_info);
    if takes_focus {
        // The one filled in from the last stroke or word leaves the other to type.
        if outline.is_empty() && !text.is_empty() {
            focus_field(ui, &outline_field, outline);
        } else {
            focus_field(ui, &text_field, text);
        }
    }
    if outline_field.changed() || text_field.changed() {
        app.describe_entry(outline, text);
    }
    let enter = entered(ui, &outline_field) || entered(ui, &text_field);
    (enter, focused(&outline_field, &text_field))
}

/// Returns which of the fields of an outline and a text has the keyboard focus.
fn focused(outline: &egui::Response, text: &egui::Response) -> Option<EntryField> {
    if outline.has_focus() {
        Some(EntryField::Outline)
    } else {
        text.has_focus().then_some(EntryField::Text)
    }
}

/// Draws the entry being changed, and returns the field with the focus.
fn draw_edited_entry(app: &mut App, ui: &mut Ui, mut edited: EditedEntry) -> Option<EntryField> {
    let takes_focus = std::mem::take(&mut app.focus_lookup);
    let EditedEntry {
        entry,
        outline,
        text,
    } = &mut edited;
    let (enter, focus) = draw_entry_fields(app, ui, outline, text, takes_focus);
    let source = &app.session.dictionaries()[entry.dictionary].source;
    ui.weak(format!("In {}", app.session.short_name(source)));
    let (saves, back) = draw_answers(ui, "Back", |ui| ui.button("Save").clicked());
    let done = ((saves || enter) && app.replace_entry(&edited)) || back;
    draw_entry_error(app, ui);
    if done {
        app.stop_editing();
    } else {
        app.edited = Some(edited);
    }
    focus
}

/// Draws the fields of a filter, the first of which may take the focus. Returns whether the filter
/// changed and the field with the focus.
fn draw_filter(
    ui: &mut Ui,
    filter: &mut EntryFilter,
    takes_focus: bool,
) -> (bool, Option<EntryField>) {
    ui.columns(2, |columns| {
        let text = field(&mut columns[0], "Text starts with", &mut filter.text);
        if takes_focus {
            focus_field(&columns[0], &text, &filter.text);
            text.scroll_to_me(None);
        }
        let outline = field(&mut columns[1], "Outline starts with", &mut filter.outline);
        let changed = outline.changed() || text.changed();
        (changed, focused(&outline, &text))
    })
}

/// Draws the text and the outline of an entry.
fn draw_entry_texts(ui: &mut Ui, entry: &FoundEntry) {
    let id = (ui.layer_id(), entry);
    LongText {
        width: ui.available_width() * SUGGESTION_TEXT,
        ..LongText::new(ui, ("text", id), &entry.text)
    }
    .show(ui);
    let outline = RichText::new(entry.outline.to_string()).monospace();
    let outline = outline.color(palette(ui).accent);
    LongText::new(ui, ("outline", id), outline).show(ui);
}

/// Returns the height of a list of entries, up to a limit, with which its window fits the screen.
fn entry_list_height(ui: &Ui, limit: f32) -> f32 {
    let screen = ui.ctx().content_rect().height();
    (screen - AROUND_ENTRIES).clamp(0.0, limit)
}

/// Draws the entries of one dictionary, and returns the field with the focus.
fn draw_view(
    app: &mut App,
    ui: &mut Ui,
    source: &DictionarySource,
    filter: &mut EntryFilter,
) -> Option<EntryField> {
    let takes_focus = std::mem::take(&mut app.focus_window);
    let (changed, focus) = draw_filter(ui, filter, takes_focus);
    if changed {
        app.view_entries(source, filter);
    }
    let entries = app.viewed.as_deref().unwrap_or_default();
    let height = ui.text_style_height(&egui::TextStyle::Body);
    let list_height = entry_list_height(ui, VIEW_HEIGHT);
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    // A large dictionary has too many entries to draw them all.
    ScrollArea::vertical()
        .max_height(list_height)
        .min_scrolled_height(list_height)
        .auto_shrink(false)
        .show_rows(ui, height, entries.len(), |ui, rows| {
            for entry in &entries[rows] {
                let size = vec2(ui.available_width(), height);
                ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                    ui.set_height(height);
                    draw_entry_texts(ui, entry);
                });
            }
        });
    ui.weak(match entries.len() {
        _ if app.viewed.is_none() => "Reading…".to_owned(),
        0 if filter.is_blank() => "No entries to list".to_owned(),
        count => counted(count, "entr", "y", "ies"),
    });
    focus
}

/// Draws a row for each entry found, with the buttons to change and remove it.
fn draw_found_entries(app: &mut App, ui: &mut Ui) {
    let mut edit = None;
    let mut remove = None;
    for entry in &app.found_entries.0 {
        let Some(dictionary) = app.session.dictionaries().get(entry.dictionary) else {
            continue;
        };
        let writable = dictionary.source.writable().is_some();
        ui.horizontal(|ui| {
            let width = ui.available_width() * ENTRY_SOURCE;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = app.session.short_name(&dictionary.source);
                let read_only = format!("{name} is read-only");
                let removes = ui.add_enabled(writable, egui::Button::new("×"));
                set_label(
                    ui,
                    &removes,
                    &format!("Remove {} → {}", entry.outline, entry.text),
                );
                let removes = removes
                    .on_hover_text("Remove from the file")
                    .on_disabled_hover_text(&read_only);
                if removes.clicked() {
                    remove = Some(entry.clone());
                }
                let edits = ui.add_enabled(writable, egui::Button::new("Edit"));
                if edits.on_disabled_hover_text(read_only).clicked() {
                    edit = Some(entry.clone());
                }
                LongText {
                    width,
                    from_end: true,
                    group: Some("sources"),
                    hint: file_hint(app, &dictionary.source),
                    ..LongText::new(ui, ("source", entry), RichText::new(name).weak())
                }
                .show(ui);
                if !dictionary.enabled {
                    ui.weak("Off:");
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    draw_entry_texts(ui, entry);
                });
            });
        });
    }
    if let Some(entry) = edit {
        app.edit_entry(entry);
    } else if let Some(entry) = remove {
        app.remove_entry(&entry);
    }
}

/// Draws the open window, as Plover's add-translation and dictionary tools, and returns its field
/// with the focus.
fn draw_window(app: &mut App, ctx: &egui::Context) -> Option<EntryField> {
    let mut window = app.window.take()?;
    let title = match &window {
        Window::AddTranslation { .. } => "Add translation".to_owned(),
        Window::View { source, .. } => {
            format!("Entries of {}", app.session.short_name(source))
        }
    };
    // An entry being changed in the lookup would also take the key.
    let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let width = match window {
        Window::View { .. } => 560.0,
        Window::AddTranslation { .. } => 400.0,
    };
    let mut focus = None;
    let shown = egui::Window::new(title.as_str())
        .title_bar(false)
        .resizable(false)
        .default_width(width)
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            close |= draw_window_heading(ui, &title);
            match &mut window {
                Window::AddTranslation {
                    outline,
                    text,
                    target,
                } => {
                    let enter;
                    let takes_focus = std::mem::take(&mut app.focus_window);
                    (enter, focus) = draw_entry_fields(app, ui, outline, text, takes_focus);
                    draw_target(app, ui, target);
                    let (adds, cancels) = draw_answers(ui, "Cancel", |ui| {
                        ui.add_enabled(target.is_some(), egui::Button::new("Add"))
                            .on_disabled_hover_text("No dictionary takes entries")
                            .clicked()
                    });
                    if adds || enter {
                        app.save_entry(*target, outline, text);
                    }
                    close |= adds || enter || cancels;
                }
                Window::View { source, filter } => focus = draw_view(app, ui, source, filter),
            }
        });
    if close {
        app.close_window();
        return None;
    }
    // A window whose size changed moves back to the middle only when it is drawn again.
    if let Some(rect) = shown.map(|window| window.response.rect) {
        let id = Id::unique("last place of the window");
        let last = ctx.data(|d| d.get_temp::<egui::Rect>(id));
        ctx.data_mut(|d| d.insert_temp(id, rect));
        if last != Some(rect) {
            ctx.request_repaint();
        }
    }
    app.window = Some(window);
    focus
}

/// Draws the heading of a window as that of a card, and returns whether the user closes the window.
fn draw_window_heading(ui: &mut Ui, title: &str) -> bool {
    let mut closes = false;
    draw_heading(ui, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let close = ui.button("×");
            set_label(ui, &close, "Close window");
            closes = close.on_hover_text("Close (Esc)").clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(card_title(ui, title)).truncate());
            });
        });
    });
    closes
}

/// Draws the choice of the dictionary that takes a new entry.
fn draw_target(app: &App, ui: &mut Ui, target: &mut Option<usize>) {
    let name = |index: usize| {
        let source = &app.session.dictionaries()[index].source;
        app.session.short_name(source)
    };
    let Some(selected) = target else {
        ui.colored_label(
            palette(ui).bad,
            capitalized(&EntryError::NoDictionary.to_string()),
        );
        return;
    };
    ui.horizontal(|ui| {
        ui.set_min_height(ROW);
        let label = ui.label("Add to");
        egui::ComboBox::from_id_salt("target")
            .selected_text(name(*selected))
            .truncate()
            .show_ui(ui, |ui| {
                draw_items(ui, |ui, items| {
                    for (index, _) in app.session.writable() {
                        if items.draw(ui, index == *selected, name(index)) {
                            *selected = index;
                        }
                    }
                });
            })
            .response
            .labelled_by(label.id)
            .on_hover_text(name(*selected));
    });
}
