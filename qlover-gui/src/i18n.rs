//! Text of the window in the [`Language`] of the user, from the Fluent files in `i18n/`.

pub(crate) mod names;
#[cfg(test)]
mod test;

use std::sync::LazyLock;
#[cfg(not(test))]
use std::sync::atomic::{AtomicUsize, Ordering};

use i18n_embed::{LanguageLoader, fluent::FluentLanguageLoader, unic_langid::LanguageIdentifier};
use qlover::config::app::Language;
use rust_embed::RustEmbed;

/// Name of the file of each language, as in `i18n.toml`.
const DOMAIN: &str = "qlover";

/// Fluent files, in a folder for each language.
#[derive(RustEmbed)]
#[folder = "i18n"]
struct Messages;

/// Messages of each [`Language`], in the order of [`Language::ALL`].
static LOADERS: LazyLock<[FluentLanguageLoader; Language::ALL.len()]> =
    LazyLock::new(|| Language::ALL.map(load));

/// Index of the [`Language`] that shows.
#[cfg(not(test))]
static SHOWN: AtomicUsize = AtomicUsize::new(0);

// Tests that run at the same time in other threads show other languages.
#[cfg(test)]
thread_local! {
    /// Index of the [`Language`] that shows.
    static SHOWN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Returns the identifier that Fluent has for a [`Language`].
fn identifier(language: Language) -> LanguageIdentifier {
    let name = language.name().parse();
    name.expect("the name of a language is a BCP 47 tag")
}

/// Reads the messages of a [`Language`], with those in English for what it lacks.
fn load(language: Language) -> FluentLanguageLoader {
    let loader = FluentLanguageLoader::new(DOMAIN, identifier(Language::English));
    loader
        .load_languages(&Messages, &[identifier(language)])
        .expect("the messages in English are embedded");
    // egui would draw the invisible characters that Fluent puts around arguments.
    loader.set_use_isolating(false);
    loader
}

/// Shows the messages in a [`Language`] from now on.
pub(crate) fn show(language: Language) {
    let index = Language::ALL.iter().position(|l| *l == language);
    let index = index.unwrap_or_default();
    #[cfg(not(test))]
    SHOWN.store(index, Ordering::Relaxed);
    #[cfg(test)]
    SHOWN.set(index);
}

/// Returns the messages in the [`Language`] that shows, for [`fl`].
pub(crate) fn loader() -> &'static FluentLanguageLoader {
    #[cfg(not(test))]
    let index = SHOWN.load(Ordering::Relaxed);
    #[cfg(test)]
    let index = SHOWN.get();
    &LOADERS[index]
}

/// Returns a message of the Fluent files by its ID, as in `fl!("profile-clone-hint", name = name)`.
///
/// An unknown ID or a missing argument does not compile.
macro_rules! fl {
    ($($message:tt)*) => {
        ::i18n_embed_fl::fl!($crate::i18n::loader(), $($message)*)
    };
}
pub(crate) use fl;
