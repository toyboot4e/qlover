//! Actions as files write them: in `[actions]` of the configuration, and of `plugin.toml`.
//!
//! ```toml
//! [actions]
//! ime_on = "Hangul"                                                        # keys
//! ime_off = { linux = "Hangul_Hanja", windows = "Hangul_Hanja", macos = "Eisu_toggle" }
//! lock = { run = ["loginctl", "lock-session"] }                            # a program
//! calc = { run = { linux = ["gnome-calculator"], macos = ["open", "-a", "Calculator"] } }
//! ```
//!
//! Keys are in the notation of key combinations, which [`ActionConfig::check`] checks apart, as a
//! schema cannot tell the names of keys. A program gets its arguments without a shell.

#[cfg(test)]
mod test;

use serde::Deserialize;

use crate::{
    action::Action,
    output::key_combo::{self, KeyComboError},
};

/// Action as a file writes it, with what it does on each platform.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "toml::Value")]
pub enum ActionConfig {
    /// Keys to tap on every platform, as a key combination.
    Keys(String),
    /// Keys to tap on each platform, as key combinations.
    PerPlatformKeys(PerPlatform<String>),
    /// Program and its arguments to run on every platform.
    Run(Vec<String>),
    /// Program and its arguments to run on each platform.
    PerPlatformRun(PerPlatform<Vec<String>>),
}

/// Value for each platform that has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerPlatform<T> {
    /// Value on Linux.
    pub linux: Option<T>,
    /// Value on Windows.
    pub windows: Option<T>,
    /// Value on macOS.
    pub macos: Option<T>,
}

impl<T> PerPlatform<T> {
    /// Returns the value of the running platform, or `None` if it has none.
    pub fn current(&self) -> Option<&T> {
        if cfg!(target_os = "linux") {
            self.linux.as_ref()
        } else if cfg!(windows) {
            self.windows.as_ref()
        } else if cfg!(target_os = "macos") {
            self.macos.as_ref()
        } else {
            None
        }
    }

    /// Returns the values of the platforms that have one.
    fn values(&self) -> impl Iterator<Item = &T> {
        [&self.linux, &self.windows, &self.macos]
            .into_iter()
            .flatten()
    }

    /// Reads a table by platform, each value with a function.
    fn read(
        table: toml::Table,
        mut read: impl FnMut(toml::Value) -> Result<T, String>,
    ) -> Result<Self, String> {
        let mut values = Self {
            linux: None,
            windows: None,
            macos: None,
        };
        for (platform, value) in table {
            let slot = match platform.as_str() {
                "linux" => &mut values.linux,
                "windows" => &mut values.windows,
                "macos" => &mut values.macos,
                _ => {
                    return Err(format!(
                        "unknown platform {platform:?}, not `linux`, `windows` or `macos`"
                    ));
                }
            };
            *slot = Some(read(value).map_err(|e| format!("{platform}: {e}"))?);
        }
        Ok(values)
    }
}

impl ActionConfig {
    /// Checks that the keys of every platform parse.
    ///
    /// # Errors
    ///
    /// Returns the [`KeyComboError`] of the first that does not.
    pub fn check(&self) -> Result<(), KeyComboError> {
        let mut combos: Box<dyn Iterator<Item = &String>> = match self {
            Self::Keys(combo) => Box::new(std::iter::once(combo)),
            Self::PerPlatformKeys(combos) => Box::new(combos.values()),
            Self::Run(_) | Self::PerPlatformRun(_) => Box::new(std::iter::empty()),
        };
        combos.try_for_each(|combo| key_combo::parse(combo).map(drop))
    }

    /// Returns what the action does on the running platform, or `None` if it does nothing there or
    /// its keys do not parse, which [`check`](Self::check) tells.
    pub fn action(&self) -> Option<Action> {
        let keys = |combo: &str| key_combo::parse(combo).ok().map(Action::Keys);
        match self {
            Self::Keys(combo) => keys(combo),
            Self::PerPlatformKeys(combos) => keys(combos.current()?),
            Self::Run(command) => Some(Action::Run(command.clone())),
            Self::PerPlatformRun(commands) => Some(Action::Run(commands.current()?.clone())),
        }
    }

    /// Returns whether it runs a program on any platform.
    pub fn runs(&self) -> bool {
        matches!(self, Self::Run(_) | Self::PerPlatformRun(_))
    }
}

/// Reads a key combination, whose keys [`ActionConfig::check`] checks.
fn keys(value: toml::Value) -> Result<String, String> {
    match value {
        toml::Value::String(combo) => Ok(combo),
        _ => Err("keys are a key combination in a string".to_owned()),
    }
}

/// Reads a program and its arguments.
fn command(value: toml::Value) -> Result<Vec<String>, String> {
    let toml::Value::Array(args) = value else {
        return Err("a program is an array of itself and its arguments".to_owned());
    };
    let args = args.into_iter().map(|arg| match arg {
        toml::Value::String(arg) => Ok(arg),
        _ => Err("a program and its arguments are strings".to_owned()),
    });
    let args = args.collect::<Result<Vec<_>, _>>()?;
    if args.is_empty() {
        return Err("a program is not an empty array".to_owned());
    }
    Ok(args)
}

impl TryFrom<toml::Value> for ActionConfig {
    type Error = String;

    fn try_from(value: toml::Value) -> Result<Self, Self::Error> {
        match value {
            toml::Value::String(_) => keys(value).map(Self::Keys),
            toml::Value::Table(mut table) => match table.remove("run") {
                Some(_) if !table.is_empty() => {
                    Err("a table with `run` has nothing else".to_owned())
                }
                Some(toml::Value::Table(commands)) => {
                    PerPlatform::read(commands, command).map(Self::PerPlatformRun)
                }
                Some(value) => command(value).map(Self::Run),
                None => PerPlatform::read(table, keys).map(Self::PerPlatformKeys),
            },
            _ => Err(
                "an action is a key combination, a table of them by platform, or `{ run = [...] }`"
                    .to_owned(),
            ),
        }
    }
}
