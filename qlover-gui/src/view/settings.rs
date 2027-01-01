//! Pages of the settings.

use eframe::egui::{self, Frame, Margin, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};
use qlover::{
    cli::Args,
    config::{
        Profile, Setting, SpacePlacement,
        app::{AppSetting, Appearance, WindowLayout},
        portable::{self, PORTABLE_DIR},
        shorten_home,
    },
    input::chord::ChordMode,
    model::board::BoardShape,
};

use super::{
    bar::{draw_devices, layout_row},
    icon::{draw_icon, mark},
    keymap::draw_keymap,
    plugins::draw_plugins_page,
    profiles::draw_profiles,
    update::draw_update_settings,
    widgets::{
        ActionButton, CARD_MARGIN, DENSE_GAP, LongText, ROW, capitalized, card_title,
        card_with_margin, check_row, choice_name, choice_row, counted, draw_card_line,
        draw_field_row, draw_group, draw_items, draw_link, draw_section, draw_tab_row, drop_down,
        focus_field, focus_stroke, is_macos, join_card_tab, light_row, palette, set_label,
        split_row, tab_name,
    },
};
use crate::app::{App, SettingsPage};

/// Note beside the heading of settings that do nothing for Gemini PR, which names the others.
pub(crate) const NOT_FOR_GEMINI_PR: &str = "Plover HID and ordinary keyboards only";

/// Size of the icon of Qlover.
const ICON: f32 = 48.0;

/// Page of the source code.
const REPOSITORY: &str = "https://github.com/toyboot4e/qlover";

/// Width of the field of a number, for the longest one.
const NUMBER_WIDTH: f32 = 80.0;

/// Width of the list of the profiles beside their settings.
const PROFILE_LIST: f32 = 344.0;

/// Narrowest inside of a card with the list of the profiles beside their settings.
const WIDE_PROFILES: f32 = 690.0;

/// Narrowest inside of a card whose heading names the list of the keyboards in full.
const FULL_TITLE: f32 = 240.0;

/// Returns whether a setting shows without opening the settings, or with another one there.
fn is_elsewhere(setting: &Setting) -> bool {
    matches!(
        setting,
        Setting::GeminiPr(_) | Setting::Keyboard(_) | Setting::Board(_)
    )
}

/// Draws the open page of the settings in a card, below the tabs of all, which stay as it scrolls.
pub(super) fn draw_settings(app: &mut App, ui: &mut Ui) {
    let card = ui.scope(|ui| {
        // The margin is that of the contents, as the names of tabs in it start at its edge.
        card_with_margin(ui, 0.0, |ui| {
            // The card fills the window, whatever the open page holds.
            ui.set_min_height(ui.available_height());
            let inside = ui.max_rect();
            ui.painter().add(mark(ui, inside));
            let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
            let sides = Margin::symmetric(CARD_MARGIN as i8, 0);
            Frame::new().inner_margin(sides).show(ui, |ui| {
                draw_tab_row(ui, 0.0, SettingsPage::ALL.len(), |ui| {
                    draw_page_names(app, ui)
                });
            });
            ui.spacing_mut().item_spacing.y = gap;
            let is_wide = ui.available_width() - 2.0 * CARD_MARGIN >= WIDE_PROFILES;
            if app.settings_page == SettingsPage::Profiles && is_wide {
                draw_profile_columns(app, ui);
                return;
            }
            scroll_page(ui, app.settings_page, CARD_MARGIN, |ui| {
                match app.settings_page {
                    SettingsPage::Profiles => draw_profiles_page(app, ui),
                    SettingsPage::Keymaps => draw_keymap(app, ui),
                    SettingsPage::Plugins => draw_plugins_page(app, ui),
                    SettingsPage::Application => draw_app_settings(app, ui),
                }
            });
        });
    });
    join_card_tab(ui, card.response.rect);
}

/// Draws the names of the pages of the settings.
fn draw_page_names(app: &mut App, ui: &mut Ui) {
    for page in SettingsPage::ALL {
        let first = page == SettingsPage::Profiles;
        if tab_name(ui, page == app.settings_page, first, page.label()).clicked() {
            app.settings_page = page;
        }
    }
}

/// Draws what scrolls by itself in a part of the card of the settings, `top` below what is above.
fn scroll_page(ui: &mut Ui, id: impl egui::AsIdSalt, top: f32, contents: impl FnOnce(&mut Ui)) {
    // The space between rows is not above the first one.
    let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let margin = Margin {
                top: top as i8,
                ..Margin::same(CARD_MARGIN as i8)
            };
            Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = gap;
                ui.set_width(ui.available_width());
                contents(ui);
            });
        });
    ui.spacing_mut().item_spacing.y = gap;
}

/// Draws the profiles above the settings of the one in use.
fn draw_profiles_page(app: &mut App, ui: &mut Ui) {
    let inside = ui.available_rect_before_wrap();
    ui.scope(|ui| draw_profiles(app, ui, false));
    ui.add_space(CARD_MARGIN - ui.spacing().item_spacing.y);
    draw_card_line(ui, inside.with_max_y(ui.cursor().top()));
    let section = draw_section_names(app, ui);
    ui.scope(|ui| draw_profile_settings(app, ui, section));
}

/// Draws the profiles on the left of the settings of the one in use. Each scrolls by itself, below
/// the names of the sections.
fn draw_profile_columns(app: &mut App, ui: &mut Ui) {
    let area = ui.available_rect_before_wrap();
    let line = area.left() + PROFILE_LIST + 2.0 * CARD_MARGIN;
    let column = |area| egui::UiBuilder::new().max_rect(area);
    let mut list = ui.new_child(column(area.with_max_x(line)));
    scroll_page(&mut list, "profiles", CARD_MARGIN, |ui| {
        draw_profiles(app, ui, true);
    });
    let mut settings = ui.new_child(column(area.with_min_x(line)));
    let gap = std::mem::replace(&mut settings.spacing_mut().item_spacing.y, 0.0);
    let sides = Margin::symmetric(CARD_MARGIN as i8, 0);
    let section = Frame::new()
        .inner_margin(sides)
        .show(&mut settings, |ui| draw_section_names(app, ui))
        .inner;
    settings.spacing_mut().item_spacing.y = gap;
    scroll_page(&mut settings, section, gap, |ui| {
        draw_profile_settings(app, ui, section);
    });
    ui.allocate_rect(area, Sense::hover());
    ui.painter()
        .vline(line, area.y_range(), (1.0, palette(ui).border));
}

/// Draws the names of the sections of the settings of a profile. Returns the open one.
fn draw_section_names(app: &mut App, ui: &mut Ui) -> &'static str {
    let mut settings = app.session.settings();
    settings.retain(|setting| !is_elsewhere(setting));
    let mut sections = settings.iter().map(Setting::section).collect::<Vec<_>>();
    sections.dedup();
    // The system brings dictionaries, so they come after it.
    let system = sections.iter().position(|section| *section == "System");
    sections.insert(system.map_or(sections.len(), |at| at + 1), DICTIONARIES);
    let shown = app.settings_section.unwrap_or(sections[0]);
    draw_tab_row(ui, 0.0, sections.len(), |ui| {
        for section in sections {
            if tab_name(ui, section == shown, false, section).clicked() {
                app.settings_section = Some(section);
            }
        }
    });
    shown
}

/// Returns the heading above a setting, if it is the first of a group.
fn group_title(setting: &Setting) -> Option<&'static str> {
    match setting {
        Setting::System(_) | Setting::ChordMode(_) | Setting::SpacePlacement(_) => {
            Some(setting.label())
        }
        Setting::DoubleTapRepeat(_) => Some("Repeat"),
        Setting::StartCapitalized(_) => Some("First word"),
        Setting::UndoLevels(_) => Some("Typing"),
        _ => None,
    }
}

/// Section of a profile with its dictionaries, which are no [`Setting`].
const DICTIONARIES: &str = "Dictionaries";

/// Draws how many dictionaries the profile in use has, and the button that shows them in their tab.
fn draw_dictionary_summary(app: &mut App, ui: &mut Ui) {
    let dictionaries = app.session.dictionaries();
    let mut summary = counted(dictionaries.len(), "dictionar", "y", "ies");
    let off = dictionaries.iter().filter(|d| !d.enabled).count();
    if off > 0 {
        summary = format!("{summary}, {off} off");
    }
    ui.horizontal(|ui| {
        ui.label(summary);
        let edit = ui.button("Edit dictionaries");
        if edit.on_hover_text("Show them in their tab").clicked() {
            app.show_dictionaries();
        }
    });
}

/// Draws the settings of the profile in use in a section.
fn draw_profile_settings(app: &mut App, ui: &mut Ui, section: &str) {
    let mut settings = app.session.settings();
    settings.retain(|setting| !is_elsewhere(setting) && setting.section() == section);
    ui.spacing_mut().interact_size.y = ROW;
    ui.spacing_mut().item_spacing.y = DENSE_GAP;
    if section == DICTIONARIES {
        draw_dictionary_summary(app, ui);
    }
    if settings.iter().any(|s| matches!(s, Setting::LogStrokes(_))) {
        draw_log_path(app, ui);
    }
    for setting in settings {
        if let Some(title) = group_title(&setting) {
            // The user reads it before trying them, unlike a note below them.
            let note = setting.note().map_or("", |_| NOT_FOR_GEMINI_PR);
            draw_group(ui, title, note);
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

/// Draws a setting of the application with its few choices by their names.
fn draw_app_choice(
    app: &mut App,
    ui: &mut Ui,
    current: AppSetting,
    choices: [(&str, AppSetting); 3],
) {
    draw_group(ui, current.label(), "");
    let defaults = [
        AppSetting::Appearance(Appearance::default()),
        AppSetting::Layout(WindowLayout::default()),
    ];
    for (name, choice) in choices {
        let is_current = choice == current;
        let name = choice_name(capitalized(name), defaults.contains(&choice));
        let row = match choice {
            AppSetting::Layout(layout) => layout_row(ui, is_current, &name, layout),
            _ => choice_row(ui, is_current, name),
        };
        if row.clicked() && !is_current {
            app.set_app(choice);
        }
    }
}

/// Draws the settings of the application.
fn draw_app_settings(app: &mut App, ui: &mut Ui) {
    let settings = app.session.config().app();
    let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, DENSE_GAP);
    ui.spacing_mut().interact_size.y = ROW;
    let appearances = Appearance::ALL.map(|a| (a.name(), AppSetting::Appearance(a)));
    draw_app_choice(
        app,
        ui,
        AppSetting::Appearance(settings.appearance),
        appearances,
    );
    let layouts = WindowLayout::ALL.map(|l| (l.name(), AppSetting::Layout(l)));
    draw_app_choice(app, ui, AppSetting::Layout(settings.layout), layouts);
    let keep_running = (
        AppSetting::KeepRunning as fn(bool) -> _,
        settings.keep_running,
    );
    draw_group(ui, "Window", "");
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
        let mut check = check_row(ui, &mut on, label);
        if matches!(setting(on), AppSetting::KeepRunning(_)) {
            check = check.on_hover_ui(|ui| {
                ui.horizontal(|ui| {
                    draw_icon(ui, ICON);
                    ui.label(if is_macos(ui.ctx()) {
                        "Look for this icon in the menu bar, at the top right of the screen"
                    } else {
                        "Look for this icon in the system tray, beside the clock"
                    });
                });
            });
        }
        if check.changed() {
            app.set_app(setting(on));
        }
    }
    if let Some((_, mut on)) = app.startup
        && check_row(ui, &mut on, "Start at login").changed()
    {
        app.start_at_login(on);
    }
    draw_update_settings(app, ui);
    ui.spacing_mut().item_spacing.y = gap;
    draw_section(ui, "Configuration folder");
    let dir = shorten_home(app.session.config().dir());
    ui.horizontal(|ui| {
        let buttons = |ui: &mut Ui| {
            let open = ActionButton::new("Open folder").hint("Show it in the file manager");
            if open.clicked(ui) {
                app.show_config_dir();
            }
            let reload = ActionButton::new("Reload")
                .label("Reload the configuration")
                .hint("Read the configuration and the dictionaries again");
            if reload.clicked(ui) {
                app.reload_config();
            }
        };
        split_row(ui, buttons, |ui| {
            ui.label("In use");
            LongText::new(ui, "configuration folder", RichText::new(dir).weak()).show(ui);
        });
    });
    if portable::has(app.session.config()) {
        ui.weak(format!(
            "Portable: settings are kept next to Qlover in {PORTABLE_DIR}/"
        ));
    }
    let named = !app.config_dir.trim().is_empty();
    let mut chooses = false;
    let edit = TextEdit::singleline(&mut app.config_dir).hint_text("Other folder path");
    let asked = draw_field_row(ui, "Path of the configuration folder", edit, |ui| {
        chooses = ActionButton::new("Choose…")
            .hint("Pick another folder to use")
            .clicked(ui);
        ActionButton::new("Load")
            .enabled(named, "Enter a path first")
            .clicked(ui)
    });
    if chooses {
        app.open_config_dir();
    } else if asked.button || (named && asked.enter) {
        app.switch_config_dir();
    }
    let size = vec2(ui.available_width(), CARD_MARGIN);
    let (space, _) = ui.allocate_exact_size(size, Sense::hover());
    draw_card_line(ui, space.with_max_y(space.center().y));
    ui.horizontal(|ui| {
        draw_icon(ui, ICON);
        ui.weak(Args::TITLE);
        draw_link(ui, "GitHub", REPOSITORY);
    });
}

/// Draws a setting with the control to change it.
pub(super) fn draw_setting(app: &mut App, ui: &mut Ui, setting: Setting) {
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
        Setting::Board(shape) => {
            draw_board_list(app, ui, shape);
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
        Setting::UnicodeInput(on) => draw_switch(app, ui, setting, on, Setting::UnicodeInput),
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
        let open = ActionButton::new("Open folder").hint("Show it in the file manager");
        let ((), opens) = split_row(
            ui,
            |ui| open.clicked(ui),
            |ui| {
                ui.label("Log file");
                let path = shorten_home(&app.session.log_path());
                LongText::new(ui, "log file", RichText::new(path).weak()).show(ui);
            },
        );
        if opens {
            app.show_log_dir();
        }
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

/// Draws the values that a setting can take, each in a row.
fn draw_choices(app: &mut App, ui: &mut Ui, setting: Setting, choices: &[Setting]) {
    ui.vertical(|ui| {
        let defaults = Profile::default().settings();
        for value in choices {
            let selected = *value == setting;
            let name = choice_name(value_label(value), defaults.contains(value));
            let is_system = matches!(value, Setting::System(_));
            let problem = app
                .session
                .system_problem()
                .filter(|_| selected && is_system);
            let mut choice = match problem {
                Some((status, why)) => {
                    ui.horizontal(|ui| {
                        let choice = choice_row(ui, selected, name);
                        ui.colored_label(palette(ui).bad, status).on_hover_text(why);
                        choice
                    })
                    .inner
                }
                None => choice_row(ui, selected, name),
            };
            if let Setting::ChordMode(mode) = value {
                choice = choice.on_hover_text(chord_mode_hint(*mode));
            }
            if choice.clicked() && !selected {
                app.set(value.clone());
            }
        }
    });
}

/// Draws the list of the keyboards to show, and returns the one to preview, which is under the
/// pointer or has the keyboard focus.
pub(super) fn draw_board_list(app: &mut App, ui: &mut Ui, shape: BoardShape) -> Option<BoardShape> {
    let setting = Setting::Board(shape);
    let has_room = ui.available_width() >= FULL_TITLE;
    let title = if has_room {
        setting.label()
    } else {
        "Keyboard"
    };
    ui.label(card_title(ui, title));
    let (mut picked, mut pointed) = (shape, None);
    let list = drop_down(ui, setting.key(), value_label(&setting), |ui| {
        draw_items(ui, |ui, items| {
            for choice in BoardShape::ALL {
                if items.draw(ui, choice == shape, value_label(&Setting::Board(choice))) {
                    picked = choice;
                }
            }
            pointed = items.hovered.or(items.focused);
        });
    });
    set_label(ui, &list, setting.label());
    if picked != shape {
        app.set(Setting::Board(picked));
        return None;
    }
    pointed
        .map(|i| BoardShape::ALL[i])
        .filter(|pointed| *pointed != shape)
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
    drop_down(ui, setting.key(), value_label(setting), |ui| {
        draw_items(ui, |ui, items| {
            for choice in choices() {
                if items.draw(ui, choice == *setting, value_label(&choice)) {
                    picked = choice;
                }
            }
        });
    })
    .labelled_by(label.id);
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
    if check_row(ui, &mut on, setting.label()).changed() {
        app.set(make(on));
    }
}

/// Returns when a stroke ends in a chord mode.
pub(crate) fn chord_mode_hint(mode: ChordMode) -> &'static str {
    match mode {
        ChordMode::FirstUp => "The stroke ends as soon as you release any key",
        ChordMode::AllKeysUp => "The stroke ends once you release all keys",
        ChordMode::Arpeggiate => "Press keys one by one, and space to end the stroke",
    }
}

/// Draws the number of a setting, which is saved once the user is done dragging or typing it. A
/// click anywhere in its row starts to type it, and a button sets a changed one back.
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
    let row = light_row(ui, id.with("row"));
    let label = ui.add(egui::Label::new(setting.label()).selectable(false));
    let field = ui.scope(|ui| {
        ui.visuals_mut().widgets.inactive.weak_bg_fill = ui.visuals().text_edit_bg_color();
        let number = egui::DragValue::new(&mut n).range(N::MIN..=N::from_f64(100_000.0));
        ui.add(number.min_size(vec2(NUMBER_WIDTH, ROW)))
    });
    let field = field.inner.labelled_by(label.id);
    let default = Profile::default().settings();
    let default = default.into_iter().find(|s| s.key() == setting.key());
    if let Some(default) = default.filter(|default| *default != setting) {
        let reset = ui.button(format!("Reset to {}", value_label(&default)));
        set_label(ui, &reset, &format!("Reset {}", setting.label()));
        if reset.clicked() {
            ui.data_mut(|d| d.remove_temp::<f64>(id));
            app.set(default);
            return;
        }
    }
    if row.clicked() {
        // As a click on the field does, so that what the user types replaces the number.
        focus_field(ui, &field, &n.to_f64().to_string());
    }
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
