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
    ActionButton, CARD_MARGIN, DENSE_GAP, LongText, ROW, card, card_title, choice_row,
    collapsing_row, confirm, draw_error, draw_field_row, draw_group, draw_link, draw_section,
    draw_section_line, fill_row, from_right, palette, section_title, split_row,
};
use crate::{
    app::{App, InstallFailure, Installed, SourceChange},
    i18n::{fl, names},
};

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
        let (done, error) = (names::done(done), format!("{error:#}"));
        let failure = match source {
            Some(source) => fl!(
                "plugin-failed-source",
                what = source.as_str(),
                done = done,
                error = error
            ),
            None => fl!("plugin-failed", done = done, error = error),
        };
        draw_error(ui, &failure);
    }
}

/// Draws what the last command on plugins did.
fn draw_installed(ui: &mut Ui, installed: &Installed) {
    let Installed { name, done, .. } = installed;
    if installed.plugin.is_none() {
        ui.colored_label(palette(ui).good, names::plugin_done(done, name));
    }
    if let Some(problem) = &installed.problem {
        let problem = if installed.plugin.is_some() {
            fl!(
                "plugin-reload-failed",
                name = name.as_str(),
                done = names::done(done),
                problem = problem.as_str()
            )
        } else {
            problem.clone()
        };
        draw_error(ui, &problem);
    }
}

/// Draws how to get `git`, which installing and updating plugins needs.
fn draw_git_advice(ui: &mut Ui) {
    ui.colored_label(palette(ui).bad, fl!("plugin-git-missing"));
    ui.horizontal_wrapped(|ui| match ui.ctx().os() {
        egui::os::OperatingSystem::Mac => {
            let command = "xcode-select --install";
            ui.label(fl!("plugin-git-command"));
            ui.monospace(command);
            if ui.button(fl!("permission-copy")).clicked() {
                ui.ctx().copy_text(command.to_owned());
            }
        }
        egui::os::OperatingSystem::Windows => {
            ui.label(fl!("plugin-git-download"));
            let page = "https://git-scm.com/downloads/win";
            draw_link(ui, page, page);
        }
        _ => {
            ui.label(fl!("plugin-git-package"));
        }
    });
}

/// Draws what a new user has to do first, which is to install a system.
pub(super) fn draw_welcome(app: &mut App, ui: &mut Ui) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            draw_icon(ui, WELCOME_ICON);
            ui.label(card_title(ui, &fl!("welcome-title")));
            let dismiss =
                ActionButton::new(fl!("welcome-dismiss")).hint(fl!("welcome-dismiss-hint"));
            if from_right(ui, |ui| dismiss.clicked(ui)) {
                app.dismiss_welcome();
            }
        });
        ui.label(fl!("welcome-text", plugin = DEFAULT_PLUGIN));
        draw_portable_choice(app, ui);
        ui.horizontal_wrapped(|ui| {
            let installing = app.is_installing();
            let text = if installing {
                fl!("plugin-installing")
            } else {
                fl!("plugin-install")
            };
            if ui
                .add_enabled(!installing, egui::Button::new(text))
                .clicked()
            {
                app.plugin_url = DEFAULT_PLUGIN_URL.to_owned();
                app.install_plugin();
            }
            let source = DEFAULT_PLUGIN_URL.trim_start_matches("https://");
            ui.weak(fl!("welcome-source", source = source));
        });
        // The settings show the failure of a source.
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
    draw_group(ui, &fl!("welcome-place", plugin = DEFAULT_PLUGIN), "");
    let enabled = !app.is_installing();
    ui.add_enabled_ui(enabled, |ui| {
        ui.spacing_mut().interact_size.y = ROW;
        for (choice, text, hint) in [
            (false, fl!("welcome-user"), fl!("welcome-user-hint")),
            (
                true,
                fl!("welcome-portable"),
                fl!("welcome-portable-hint", folder = PORTABLE_DIR),
            ),
        ] {
            ui.scope(|ui| {
                let is_other = choice == other.portable;
                if is_other && !other.available {
                    ui.disable();
                }
                let row = choice_row(ui, !is_other, text, String::new()).on_hover_text(hint);
                if row.clicked() && is_other {
                    app.set_portable(choice);
                }
                let folders = (app.portable_folders)(choice);
                let folders = folders.iter().map(|dir| shorten_home(dir));
                let folders = folders.reduce(|first, second| {
                    fl!("welcome-folders-and", first = first, second = second)
                });
                let note = other.note.filter(|_| is_other).map(names::place_note);
                // A row is as tall as a button otherwise.
                ui.spacing_mut().interact_size.y = 0.0;
                for (i, line) in folders.into_iter().chain(note).enumerate() {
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
            ui.set_min_height(ROW);
            if installed.problem.is_none() {
                draw_check(ui, INSTALLED_CHECK);
            }
            let title = fl!("welcome-done", plugin = installed.name.as_str());
            ui.label(card_title(ui, &title).color(palette(ui).good));
            if from_right(ui, |ui| ui.button(fl!("welcome-close")).clicked()) {
                app.installed = None;
            }
        });
        match &installed.problem {
            Some(problem) => draw_error(ui, problem),
            None => {
                ui.label(fl!("welcome-done-text"));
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
                |text: String| ActionButton::new(text).enabled(!installing, fl!("plugins-busy"));
            let uninstall = button("×".to_owned())
                .label(fl!("plugin-uninstall-label", name = folder_name(plugin)))
                .hint(fl!("plugin-uninstall"));
            if uninstall.clicked(ui) {
                action = Some(PluginsAction::Uninstall(plugin));
            }
            if !plugin.join(".git").exists() {
                return;
            }
            let reinstall = button(fl!("plugin-reinstall")).hint(fl!("plugin-reinstall-hint"));
            if reinstall.clicked(ui) {
                action = Some(PluginsAction::Reinstall(plugin));
            }
            let update = button(fl!("plugin-update"))
                .hint(fl!("plugin-update-hint", name = folder_name(plugin)));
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
    row.response
        .on_hover_text(fl!("plugin-loaded-from", folder = dir));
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
            let title = fl!("plugin-sources", count = count, fetched = fetched);
            collapsing_row(ui, ("sources", plugin.dir()), title, draw).flatten()
        }
    };
    let is_here = |dir: &Option<PathBuf>| dir.as_deref() == Some(plugin.dir());
    let installed = list
        .installed
        .filter(|installed| is_here(&installed.plugin));
    let failure = list.failure.filter(|failure| is_here(&failure.plugin));
    if installed.is_some() || failure.is_some() {
        // ast-grep-ignore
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
                fl!("plugin-source-remove")
            } else {
                fl!("plugin-source-fetch")
            })
            .on_disabled_hover_text(if is_of_user {
                fl!("plugins-busy")
            } else {
                fl!("plugin-source-fixed")
            });
        // The description comes later, so that it still shows in full under the pointer.
        if enabled {
            fill_row(ui, behind, &check, false);
        }
        let text = match change.map(|change| change.fetched) {
            Some(true) => fl!("plugin-source-fetching"),
            Some(false) => fl!("plugin-source-removing"),
            None => source.description.unwrap_or_default().to_owned(),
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
        ui.label(section_title(ui, &fl!("plugins-title")));
        from_right(ui, |ui| {
            let reload = ActionButton::new(fl!("plugins-reload")).hint(fl!("plugins-reload-hint"));
            if reload.clicked(ui) {
                action = Some(PluginsAction::Reload);
            }
            let has_user_dir = dirs
                .iter()
                .any(|dir| matches!(dir, PluginsDir::User(path) if path.is_dir()));
            let update = ActionButton::new(fl!("plugins-update"))
                .hint(fl!("plugins-update-hint"))
                .enabled(has_user_dir && !installing, fl!("plugins-update-none"));
            if update.clicked(ui) {
                action = Some(PluginsAction::Update(None));
            }
        });
    });
    draw_section_line(ui);
    if plugins.is_empty() && errors.is_empty() {
        ui.weak(fl!("plugins-none"));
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
    draw_section(ui, &fl!("plugin-folders"));
    for (i, dir) in dirs.iter().enumerate() {
        let exists = dir.path().is_dir();
        let (origin, hint) = match dir {
            PluginsDir::Variable(_) => ("QLOVER_PLUGINS".to_owned(), fl!("plugin-folder-variable")),
            PluginsDir::User(_) => (fl!("plugin-folder-user"), fl!("plugin-folder-user-hint")),
            PluginsDir::Program(_) if !exists => continue,
            PluginsDir::Program(_) => (
                fl!("plugin-folder-program"),
                fl!("plugin-folder-program-hint"),
            ),
        };
        // Opening the one of the user creates it.
        let can_open = exists || matches!(dir, PluginsDir::User(_));
        ui.horizontal(|ui| {
            let open = ActionButton::new(fl!("folder-open"))
                .hint(fl!("folder-open-hint"))
                .enabled(can_open, fl!("plugin-folder-missing"));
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
    draw_section(ui, &fl!("plugin-install-title"));
    let ready = !installing && !url.trim().is_empty();
    let edit = TextEdit::singleline(url)
        .hint_text(fl!("plugin-install-url"))
        .interactive(!installing);
    let asked = draw_field_row(ui, &fl!("plugin-install-url-label"), edit, |ui| {
        let text = match command {
            Some("update") => fl!("plugin-updating"),
            Some("install" | "reinstall") => fl!("plugin-installing"),
            _ => fl!("plugin-install"),
        };
        let missing = if installing {
            fl!("plugins-busy")
        } else {
            fl!("plugin-install-url-first")
        };
        ActionButton::new(text)
            .hint(fl!("plugin-install-hint"))
            .enabled(ready, missing)
            .clicked(ui)
    });
    (asked.button || (ready && asked.enter)).then_some(PluginsAction::Install)
}

/// Draws the button that fills in the URL of the plugin with systems to get started.
fn draw_defaults_url(ui: &mut Ui, url: &mut String) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(fl!("plugin-install-defaults", plugin = DEFAULT_PLUGIN))
            .clicked()
        {
            *url = DEFAULT_PLUGIN_URL.to_owned();
        }
        ui.weak(fl!("plugin-install-defaults-note"));
    });
}

/// Asks whether to replace a plugin that is there already with a new copy.
pub(super) fn draw_plugin_replacement(app: &mut App, ctx: &egui::Context) {
    let Some(dir) = app.replaced_plugin.as_ref().map(|plugin| &plugin.dir) else {
        return;
    };
    let title = fl!("plugin-replace-title", name = folder_name(dir));
    let answer = confirm(
        ctx,
        "replace plugin",
        &title,
        &fl!("plugin-replace-confirm"),
        |ui| {
            ui.label(fl!("plugin-replace-text"));
            ui.weak(shorten_home(dir));
        },
    );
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
    let title = fl!("plugin-uninstall-title", name = folder_name(dir));
    let answer = confirm(
        ctx,
        "uninstall plugin",
        &title,
        &fl!("plugin-uninstall-confirm"),
        |ui| {
            if app.session.has_system_in(dir) {
                let system = app.session.system_name();
                ui.label(fl!("plugin-uninstall-system", system = system.to_string()));
            }
            ui.label(fl!("plugin-uninstall-text"));
            ui.weak(shorten_home(dir));
        },
    );
    match answer {
        Some(true) => app.uninstall_plugin(),
        Some(false) => app.uninstalled_plugin = None,
        None => {}
    }
}
