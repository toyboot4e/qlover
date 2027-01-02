//! Plugins, and the welcome that installs the first one.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{self, RichText, TextEdit, Ui};
use qlover::config::{
    ConfigError, DEFAULT_PLUGIN, DEFAULT_PLUGIN_URL, PluginsDir, SystemSource,
    plugin::{OptionalSource, Plugin, child::CommandError},
    portable::PORTABLE_DIR,
    shorten_home,
};

use super::icon::{draw_check, draw_icon};
use super::widgets::{
    ActionButton, CARD_MARGIN, DENSE_GAP, LongText, ROW, capitalized, card, card_title, choice_row,
    collapsing_row, confirm, draw_error, draw_field_row, draw_group, draw_link, draw_section,
    draw_section_line, fill_row, from_right, palette, section_title, split_row,
};
use crate::app::{App, InstallFailure, Installed, SourceChange};

/// Why the buttons of the plugins are disabled while one is installed or updated.
const BUSY_WITH_PLUGINS: &str = "Busy with a plugin";

/// Size of the icon beside the title of the welcome.
const WELCOME_ICON: f32 = 32.0;

/// Size of the check mark beside the title once the plugin of the welcome is installed.
const INSTALLED_CHECK: f32 = 20.0;

/// Most optional sources of a plugin that show without opening their list.
const OPEN_SOURCES: usize = 8;

/// Draws why the last command on plugins failed.
fn draw_failure(ui: &mut Ui, failure: &InstallFailure) {
    let InstallFailure {
        done,
        source,
        error,
        ..
    } = failure;
    if matches!(error, CommandError::NoGit) {
        draw_git_advice(ui);
    } else {
        let what = match source {
            Some(source) => format!("{source} not"),
            None => "Not".to_owned(),
        };
        draw_error(ui, &format!("{what} {done}: {error:#}"));
    }
}

/// Draws what the last command on plugins did.
fn draw_installed(ui: &mut Ui, installed: &Installed) {
    let Installed { name, done, .. } = installed;
    if installed.plugin.is_none() {
        let what = capitalized(done);
        ui.colored_label(palette(ui).good, format!("{what} {name}"));
    }
    if let Some(problem) = &installed.problem {
        let problem = if installed.plugin.is_some() {
            format!("{name} {done}, but the plugins do not load: {problem}")
        } else {
            problem.clone()
        };
        draw_error(ui, &problem);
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
pub(super) fn draw_welcome(app: &mut App, ui: &mut Ui) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            draw_icon(ui, WELCOME_ICON);
            ui.label(card_title(ui, "Welcome to Qlover!"));
            let dismiss =
                ActionButton::new("Dismiss").hint("Settings > Plugins can install it later");
            if from_right(ui, |ui| dismiss.clicked(ui)) {
                app.dismiss_welcome();
            }
        });
        ui.label(format!(
            "It needs a steno system to translate strokes. {DEFAULT_PLUGIN} has some to get \
             started."
        ));
        draw_portable_choice(app, ui);
        ui.horizontal_wrapped(|ui| {
            let installing = app.is_installing();
            let text = if installing {
                "Installing…"
            } else {
                "Install"
            };
            if ui
                .add_enabled(!installing, egui::Button::new(text))
                .clicked()
            {
                app.plugin_url = DEFAULT_PLUGIN_URL.to_owned();
                app.install_plugin();
            }
            let source = DEFAULT_PLUGIN_URL.trim_start_matches("https://");
            ui.weak(format!("from {source}"));
        });
        // The settings tell of a source.
        let failure = app.install_error.as_ref();
        if let Some(failure) = failure.filter(|failure| failure.plugin.is_none()) {
            draw_failure(ui, failure);
        }
    });
}

/// Draws where to install the plugin of the welcome, which is also where the settings are, and what
/// to know about the place not in use.
fn draw_portable_choice(app: &mut App, ui: &mut Ui) {
    let other = app.other_place();
    let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, DENSE_GAP);
    draw_group(ui, &format!("Install {DEFAULT_PLUGIN}"), "");
    let enabled = !app.is_installing();
    ui.add_enabled_ui(enabled, |ui| {
        ui.spacing_mut().interact_size.y = ROW;
        let in_portable = format!(
            "In {PORTABLE_DIR} beside the program, to carry them together. Your settings are kept \
             there too."
        );
        for (choice, text, hint) in [
            (
                false,
                "In my user folder",
                "Each user of the computer has their own. Your settings are kept there too.",
            ),
            (true, "Next to Qlover (portable)", in_portable.as_str()),
        ] {
            ui.scope(|ui| {
                let is_other = choice == other.portable;
                if is_other && !other.available {
                    ui.disable();
                }
                let row = choice_row(ui, !is_other, text).on_hover_text(hint);
                if row.clicked() && is_other {
                    app.set_portable(choice);
                }
                let folders = (app.portable_folders)(choice);
                let folders = folders.iter().map(|dir| shorten_home(dir));
                let folders = folders.collect::<Vec<_>>().join(" and ");
                let note = other.note.filter(|_| is_other).map(str::to_owned);
                // A row is as tall as a button otherwise.
                ui.spacing_mut().interact_size.y = 0.0;
                for (i, line) in [folders].into_iter().chain(note).enumerate() {
                    ui.horizontal(|ui| {
                        let spacing = ui.spacing();
                        let indent = CARD_MARGIN + spacing.icon_width + spacing.icon_spacing;
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(indent);
                        LongText::new(ui, ("place", choice, i), RichText::new(line).weak())
                            .show(ui);
                    });
                }
            });
        }
    });
    ui.spacing_mut().item_spacing.y = gap;
    ui.add_space(gap);
}

/// Draws that the plugin of the welcome is installed, in the place of the welcome.
pub(super) fn draw_welcome_end(app: &mut App, ui: &mut Ui) {
    let Some(installed) = app.installed.clone() else {
        return;
    };
    card(ui, |ui| {
        ui.horizontal(|ui| {
            if installed.problem.is_none() {
                draw_check(ui, INSTALLED_CHECK);
            }
            let title = format!("{} is installed", installed.name);
            ui.label(card_title(ui, &title).color(palette(ui).good));
            if from_right(ui, |ui| ui.button("Close").clicked()) {
                app.installed = None;
            }
        });
        match &installed.problem {
            Some(problem) => draw_error(ui, problem),
            None => {
                ui.label("Qlover is ready for your strokes. The settings have the other systems.");
            }
        }
    });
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
    /// Fetches or removes an optional source of the plugin of a folder.
    SetSource {
        /// Folder of the plugin.
        plugin: &'a Path,
        /// Name of the source.
        source: &'a str,
        /// Whether to have it.
        fetched: bool,
    },
    /// Shows a folder in the file manager.
    Open(&'a PluginsDir),
    /// Reads the plugins again.
    Reload,
    /// Installs the plugin of the URL in the text field.
    Install,
}

/// What the list of plugins shows.
pub(crate) struct PluginList<'a, 'b> {
    /// Valid plugins.
    pub(crate) plugins: &'a [Arc<Plugin>],
    /// Errors of the others.
    pub(crate) errors: &'a [Arc<ConfigError>],
    /// Folders that plugins are looked for in.
    pub(crate) dirs: &'a [PluginsDir],
    /// Systems that can be used, by their full names.
    pub(crate) systems: &'a [SystemSource],
    /// Whether a command on plugins runs.
    pub(crate) installing: bool,
    /// Source that the command is on, if it is on one.
    pub(crate) changing: Option<&'b SourceChange>,
    /// What the last command did, which shows here if it was on a source.
    pub(crate) installed: Option<&'b Installed>,
    /// Why the last command failed, which shows here if it was on a source.
    pub(crate) failure: Option<&'b InstallFailure>,
}

/// Draws the plugins with the controls to install one, and their folders.
pub(super) fn draw_plugins_page(app: &mut App, ui: &mut Ui) {
    let dirs = app.session.config().plugins_dirs();
    let installing = app.is_installing();
    let command = app.plugin_command();
    let changing = app.changing_source();
    let systems = app.session.systems();
    let plugins = app.session.plugins().to_vec();
    let errors = app.session.plugin_errors().to_vec();
    let list = PluginList {
        plugins: &plugins,
        errors: &errors,
        dirs: &dirs,
        systems: &systems,
        installing,
        changing,
        installed: app.installed.as_ref(),
        failure: app.install_error.as_ref(),
    };
    let action = draw_plugins(ui, &list);
    let install = draw_plugin_install(ui, &mut app.plugin_url, command);
    // A plugin that is not valid any more has no list of sources to tell it below.
    let is_listed = |dir: &Option<PathBuf>| {
        let dir = dir.as_deref();
        dir.is_some_and(|dir| plugins.iter().any(|plugin| plugin.dir() == dir))
    };
    if let Some(failure) = &app.install_error
        && !is_listed(&failure.plugin)
        // The welcome tells it already.
        && (failure.plugin.is_some() || !app.shows_welcome())
    {
        draw_failure(ui, failure);
    }
    if let Some(installed) = &app.installed
        && !is_listed(&installed.plugin)
    {
        draw_installed(ui, installed);
    }
    if !installing && !app.session.has_default_plugin() {
        draw_defaults_url(ui, &mut app.plugin_url);
    }
    let folder = draw_plugin_folders(ui, &dirs);
    match install.or(action).or(folder) {
        Some(PluginsAction::Update(dir)) => app.update_plugins(dir.map(folder_name)),
        Some(PluginsAction::Reinstall(dir)) => {
            app.reinstall_plugin(folder_name(dir), dir.to_owned());
        }
        Some(PluginsAction::Uninstall(dir)) => app.uninstalled_plugin = Some(dir.to_owned()),
        Some(PluginsAction::SetSource {
            plugin,
            source,
            fetched,
        }) => app.set_source(plugin, source.to_owned(), fetched),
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
    dirs.iter().any(|dir| dir.can_change(plugin))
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
        let buttons = |ui: &mut Ui| {
            if !is_of_user(plugin, dirs) {
                return;
            }
            let button =
                |text: &str| ActionButton::new(text).enabled(!installing, BUSY_WITH_PLUGINS);
            let uninstall = button("×")
                .label(format!("Uninstall {}", folder_name(plugin)))
                .hint("Uninstall…");
            if uninstall.clicked(ui) {
                action = Some(PluginsAction::Uninstall(plugin));
            }
            if !plugin.join(".git").exists() {
                return;
            }
            let reinstall = button("Reinstall…").hint("Replaces it with a new copy");
            if reinstall.clicked(ui) {
                action = Some(PluginsAction::Reinstall(plugin));
            }
            let update = button("Update").hint(format!(
                "Runs `qlover plugin update {}` to update this plugin",
                folder_name(plugin)
            ));
            if update.clicked(ui) {
                action = Some(PluginsAction::Update(Some(plugin)));
            }
        };
        split_row(ui, buttons, |ui| {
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
    let dir = shorten_home(plugin);
    row.response.on_hover_text(format!("Loaded from {dir}"));
    action
}

/// Draws the optional sources of a plugin with checkboxes that fetch and remove them, which only
/// those of the user do. Many are in a list to open. Below is how the last fetch or removal ended.
///
/// Returns what the user asks for, if anything.
fn draw_sources<'a>(
    ui: &mut Ui,
    plugin: &'a Plugin,
    list: &PluginList<'_, '_>,
) -> Option<PluginsAction<'a>> {
    let sources = plugin.optional_sources().collect::<Vec<_>>();
    let fetched = sources.iter().filter(|source| source.fetched).count();
    let count = sources.len();
    let draw = |ui: &mut Ui| {
        let mut action = None;
        for source in &sources {
            action = draw_source(ui, plugin.dir(), source, list).or(action);
        }
        action
    };
    let action = match count {
        0 => None,
        1..=OPEN_SOURCES => ui.indent(("sources", plugin.dir()), draw).inner,
        _ => {
            let title = format!("{count} optional, {fetched} downloaded");
            collapsing_row(ui, ("sources", plugin.dir()), title, draw).flatten()
        }
    };
    let is_here = |dir: &Option<PathBuf>| dir.as_deref() == Some(plugin.dir());
    let installed = list
        .installed
        .filter(|installed| is_here(&installed.plugin));
    let failure = list.failure.filter(|failure| is_here(&failure.plugin));
    if installed.is_some() || failure.is_some() {
        ui.indent(("source notice", plugin.dir()), |ui| {
            if let Some(installed) = installed {
                draw_installed(ui, installed);
            }
            if let Some(failure) = failure {
                draw_failure(ui, failure);
            }
        });
    }
    action
}

/// Draws an optional source of the plugin of a folder with its checkbox.
///
/// Returns what the user asks for, if anything.
fn draw_source<'a>(
    ui: &mut Ui,
    plugin: &'a Path,
    source: &OptionalSource<'a>,
    list: &PluginList<'_, '_>,
) -> Option<PluginsAction<'a>> {
    let change = list
        .changing
        .filter(|change| change.plugin == plugin && change.name == source.name);
    let is_of_user = is_of_user(plugin, list.dirs);
    let mut on = change.map_or(source.fetched, |change| change.fetched);
    let behind = ui.painter().add(egui::Shape::Noop);
    let row = ui.horizontal(|ui| {
        ui.set_min_height(ROW);
        ui.spacing_mut().interact_size.y = ROW;
        let enabled = is_of_user && !list.installing;
        let check = ui
            .add_enabled(enabled, egui::Checkbox::new(&mut on, source.name))
            .on_hover_text(if on {
                "Remove its files"
            } else {
                "Download it"
            })
            .on_disabled_hover_text(if is_of_user {
                BUSY_WITH_PLUGINS
            } else {
                "Only plugins in the default folder can change"
            });
        // The description comes later, so that it still shows in full under the pointer.
        if enabled {
            fill_row(ui, behind, &check, false);
        }
        let text = match change.map(|change| change.fetched) {
            Some(true) => "Downloading…",
            Some(false) => "Removing…",
            None => source.description.unwrap_or_default(),
        };
        let id = ("source", plugin, source.name);
        let text = LongText::new(ui, id, RichText::new(text).weak());
        LongText {
            selectable: false,
            ..text
        }
        .show(ui);
        check.changed()
    });
    row.inner.then_some(PluginsAction::SetSource {
        plugin,
        source: source.name,
        fetched: on,
    })
}

/// Draws the plugins with their systems, and those that are not valid with their errors. Plugins
/// that qlover can update have buttons for it, which are disabled while it installs or updates
/// some.
///
/// Returns what the user asks for, if anything.
pub(crate) fn draw_plugins<'a>(
    ui: &mut Ui,
    list: &PluginList<'a, '_>,
) -> Option<PluginsAction<'a>> {
    let PluginList {
        plugins,
        errors,
        dirs,
        systems,
        installing,
        ..
    } = *list;
    let mut action = None;
    ui.horizontal(|ui| {
        ui.set_min_height(ROW);
        ui.label(section_title(ui, "Installed"));
        from_right(ui, |ui| {
            let reload = ActionButton::new("Reload").hint("Read the plugins again");
            if reload.clicked(ui) {
                action = Some(PluginsAction::Reload);
            }
            let has_user_dir = dirs
                .iter()
                .any(|dir| matches!(dir, PluginsDir::User(path) if path.is_dir()));
            let update = ActionButton::new("Update all")
                .hint("Update the plugins in the default folder")
                .enabled(
                    has_user_dir && !installing,
                    "No plugins to update, or busy with some",
                );
            if update.clicked(ui) {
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
        let is_ready = |name: &&str| {
            let name = format!("{}/{name}", plugin.name());
            systems.iter().any(|system| system.0 == Path::new(&name))
        };
        let ready = plugin.system_names().filter(is_ready);
        let names = ready.chain(plugin.dictionary_names());
        let names = names.collect::<Vec<_>>().join(", ");
        action =
            draw_plugin_row(ui, plugin.dir(), plugin.page(), &names, dirs, installing).or(action);
        action = draw_sources(ui, plugin, list).or(action);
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
            let open = ActionButton::new("Open folder")
                .hint("Show it in the file manager")
                .enabled(can_open, "It does not exist");
            let ((), opens) = split_row(
                ui,
                |ui| open.clicked(ui),
                |ui| {
                    ui.label(origin).on_hover_text(hint);
                    let path = RichText::new(shorten_home(dir.path())).weak();
                    LongText::new(ui, ("plugin folder", i), path).show(ui);
                },
            );
            if opens {
                action = Some(PluginsAction::Open(dir));
            }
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
    command: Option<&str>,
) -> Option<PluginsAction<'static>> {
    let installing = command.is_some();
    draw_section(ui, "Install a plugin");
    let ready = !installing && !url.trim().is_empty();
    let edit = TextEdit::singleline(url)
        .hint_text("Git repository URL")
        .interactive(!installing);
    let asked = draw_field_row(ui, "Plugin URL", edit, |ui| {
        let text = match command {
            Some("update") => "Updating…",
            Some("install" | "reinstall") => "Installing…",
            _ => "Install",
        };
        let missing = if installing {
            BUSY_WITH_PLUGINS
        } else {
            "Enter a URL first"
        };
        ActionButton::new(text)
            .hint("Runs `qlover plugin install` to install it into the default folder")
            .enabled(ready, missing)
            .clicked(ui)
    });
    (asked.button || (ready && asked.enter)).then_some(PluginsAction::Install)
}

/// Draws the button that fills in the URL of the plugin with systems to get started.
fn draw_defaults_url(ui: &mut Ui, url: &mut String) {
    ui.horizontal_wrapped(|ui| {
        if ui.button(format!("Fill in {DEFAULT_PLUGIN}")).clicked() {
            *url = DEFAULT_PLUGIN_URL.to_owned();
        }
        ui.weak("Systems to get started");
    });
}

/// Asks whether to replace a plugin that is there already with a new copy.
pub(super) fn draw_plugin_replacement(app: &mut App, ctx: &egui::Context) {
    let Some(dir) = app.replaced_plugin.as_ref().map(|plugin| &plugin.dir) else {
        return;
    };
    let title = format!("Replace {}?", folder_name(dir));
    let answer = confirm(ctx, "replace plugin", &title, "Replace", |ui| {
        ui.label("A new copy replaces the one there, and changes in its folder are lost:");
        ui.weak(shorten_home(dir));
    });
    match answer {
        Some(true) => app.replace_plugin(),
        Some(false) => app.replaced_plugin = None,
        None => {}
    }
}

/// Asks whether to uninstall a plugin.
pub(super) fn draw_plugin_removal(app: &mut App, ctx: &egui::Context) {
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
        ui.weak(shorten_home(dir));
    });
    match answer {
        Some(true) => app.uninstall_plugin(),
        Some(false) => app.uninstalled_plugin = None,
        None => {}
    }
}
