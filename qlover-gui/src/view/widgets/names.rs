//! Names as they show.

use crate::{app::App, i18n::fl};
use qlover::config::{OLD_DEFAULT_PROFILE, SystemSource};

/// Returns the name of a choice, which tells whether it is the default.
pub(crate) fn choice_name(name: String, is_default: bool) -> String {
    if is_default {
        fl!("choice-default", name = name)
    } else {
        name
    }
}

/// Returns the note after the name of a choice, which is empty unless it is the default.
pub(in crate::view) fn default_note(is_default: bool) -> String {
    if is_default {
        choice_name(String::new(), true)
    } else {
        String::new()
    }
}

/// Returns the name of a profile, with a note if qlover starts with it.
pub(in crate::view) fn profile_label(app: &App, name: &str) -> String {
    let config = app.session.config();
    let is_default = config.profile_name(None) == name;
    // The note would only repeat the name, or tell nothing without others.
    if is_default && name != OLD_DEFAULT_PROFILE && config.profile_names().len() > 1 {
        fl!("choice-default", name = name)
    } else {
        name.to_owned()
    }
}

/// Returns the name of a system without that of its plugin.
pub(in crate::view) fn short_system(system: &SystemSource) -> String {
    let name = system.to_string();
    name.rsplit('/').next().unwrap_or_default().to_owned()
}

/// Returns the names of the profiles, each with that of its system unless it tells the system by
/// itself or all profiles have the same one.
pub(in crate::view) fn profile_systems(app: &App) -> Vec<(String, Option<String>)> {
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

/// Returns a text with its first letter in upper case, for those that the TUI shows in lower case.
pub(crate) fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars.clone()).collect()
}
