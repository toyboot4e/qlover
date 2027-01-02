//! Names as they show.

use eframe::egui::{
    TextStyle, Ui,
    text::{LayoutJob, TextFormat},
};

use super::palette;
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

/// Stands for the name in a text for [`with_picked_name`], as no name has it.
pub(in crate::view) const NAME_MARK: &str = "\u{1}";

/// Returns a text with a name in place of [`NAME_MARK`], in the color of what is selected, as the
/// user picked what it names.
pub(in crate::view) fn with_picked_name(ui: &Ui, text: &str, name: &str) -> LayoutJob {
    let font = TextStyle::Body.resolve(ui.style());
    let format = |color| TextFormat::simple(font.clone(), color);
    let mut job = LayoutJob::default();
    for (i, part) in text.split(NAME_MARK).enumerate() {
        if i > 0 {
            job.append(name, 0.0, format(palette(ui).accent));
        }
        job.append(part, 0.0, format(ui.visuals().text_color()));
    }
    job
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
