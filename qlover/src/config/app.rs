//! Settings of the application, which all profiles share.

use std::fmt;

use serde::Deserialize;

/// Colors of the GUI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema, serde::Serialize))]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Light or dark as the system is.
    #[default]
    System,
    /// Dark text on light backgrounds.
    Light,
    /// Light text on dark backgrounds.
    Dark,
}

impl Appearance {
    /// Every [`Appearance`], in the order that a user interface lists them.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// Returns the name of the appearance in the configuration file, such as `system`.
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// Places of the keyboard and the tabs in the window of the GUI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema, serde::Serialize))]
#[serde(rename_all = "lowercase")]
pub enum WindowLayout {
    /// Side by side in a wide window that is wider than high, and one below the other otherwise.
    Auto,
    /// Side by side.
    Columns,
    /// One below the other.
    #[default]
    Rows,
}

impl WindowLayout {
    /// Every [`WindowLayout`], in the order that a user interface lists them.
    pub const ALL: [Self; 3] = [Self::Auto, Self::Columns, Self::Rows];

    /// Returns the name of the layout in the configuration file, such as `auto`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Columns => "columns",
            Self::Rows => "rows",
        }
    }
}

/// Language of the GUI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema, serde::Serialize))]
pub enum Language {
    /// English.
    #[default]
    #[serde(rename = "en")]
    English,
    /// Japanese.
    #[serde(rename = "ja")]
    Japanese,
}

impl Language {
    /// Every [`Language`], in the order that a user interface lists them.
    pub const ALL: [Self; 2] = [Self::English, Self::Japanese];

    /// Returns the name of the language in the configuration file, which is its BCP 47 tag, such as
    /// `en`.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Japanese => "ja",
        }
    }

    /// Returns what the language calls itself, which its speakers find whatever language shows.
    pub fn label(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Japanese => "日本語",
        }
    }
}

/// Settings of the application, in the table `app` of the configuration file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct AppSettings {
    /// Language.
    pub language: Language,
    /// Colors.
    pub appearance: Appearance,
    /// Places of the keyboard and the tabs in the window.
    pub layout: WindowLayout,
    /// Whether the window stays above others.
    pub always_on_top: bool,
    /// Whether the window starts minimized.
    pub start_minimized: bool,
    /// Whether closing the window leaves Qlover running in the menu bar or the system tray.
    pub keep_running: bool,
    /// Whether to look for new versions, which only the downloads of GitHub Releases do.
    pub check_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            appearance: Appearance::default(),
            layout: WindowLayout::default(),
            always_on_top: false,
            start_minimized: false,
            keep_running: false,
            check_updates: true,
        }
    }
}

/// Value of one of the [`AppSettings`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppSetting {
    /// Language.
    Language(Language),
    /// Colors.
    Appearance(Appearance),
    /// Places of the keyboard and the tabs in the window.
    Layout(WindowLayout),
    /// Whether the window stays above others.
    AlwaysOnTop(bool),
    /// Whether the window starts minimized.
    StartMinimized(bool),
    /// Whether closing the window leaves Qlover running in the menu bar or the system tray.
    KeepRunning(bool),
    /// Whether to look for new versions.
    CheckUpdates(bool),
}

impl AppSetting {
    /// Returns the key of the setting in the configuration file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Language(_) => "language",
            Self::Appearance(_) => "appearance",
            Self::Layout(_) => "layout",
            Self::AlwaysOnTop(_) => "always_on_top",
            Self::StartMinimized(_) => "start_minimized",
            Self::KeepRunning(_) => "keep_running",
            Self::CheckUpdates(_) => "check_updates",
        }
    }

    /// Returns what a user interface calls the setting.
    pub fn label(self) -> &'static str {
        match self {
            Self::Language(_) => "Language",
            Self::Appearance(_) => "Appearance",
            Self::Layout(_) => "Layout",
            Self::AlwaysOnTop(_) => "Keep above other windows",
            Self::StartMinimized(_) => "Start minimized",
            Self::KeepRunning(_) => "Keep running when the window closes",
            Self::CheckUpdates(_) => "Look for new versions at start and once a day",
        }
    }

    /// Changes the setting of the [`AppSettings`].
    pub fn apply(self, app: &mut AppSettings) {
        match self {
            Self::Language(language) => app.language = language,
            Self::Appearance(appearance) => app.appearance = appearance,
            Self::Layout(layout) => app.layout = layout,
            Self::AlwaysOnTop(on) => app.always_on_top = on,
            Self::StartMinimized(on) => app.start_minimized = on,
            Self::KeepRunning(on) => app.keep_running = on,
            Self::CheckUpdates(on) => app.check_updates = on,
        }
    }

    /// Returns the value as the configuration file has it.
    pub(super) fn to_toml(self) -> toml_edit::Value {
        match self {
            Self::Language(language) => language.name().into(),
            Self::Appearance(appearance) => appearance.name().into(),
            Self::Layout(layout) => layout.name().into(),
            Self::AlwaysOnTop(on)
            | Self::StartMinimized(on)
            | Self::KeepRunning(on)
            | Self::CheckUpdates(on) => on.into(),
        }
    }
}

impl fmt::Display for AppSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Language(language) => f.write_str(language.label()),
            Self::Appearance(appearance) => f.write_str(appearance.name()),
            Self::Layout(layout) => f.write_str(layout.name()),
            Self::AlwaysOnTop(on)
            | Self::StartMinimized(on)
            | Self::KeepRunning(on)
            | Self::CheckUpdates(on) => f.write_str(if *on { "on" } else { "off" }),
        }
    }
}
