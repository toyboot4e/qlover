//! Log file of strokes and translations, in the format of Plover's `strokes.log`.

#[cfg(test)]
mod test;

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use jiff::ZonedDateTime;

use crate::model::{
    dictionary::{Output, escape},
    keys::{StenoKeyboardLayout, Stroke},
    translation::{Diff, Translation},
};

/// Size in bytes that a log file stays under, as in Plover.
const MAX_BYTES: u64 = 10_000_000;

/// Number of full log files kept, as in Plover.
const BACKUPS: usize = 9;

/// What to log and where.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogOptions {
    /// File to append to.
    ///
    /// Full ones get the suffixes `.1` to `.9`, the newest first.
    pub path: PathBuf,
    /// Whether to log strokes.
    pub strokes: bool,
    /// Whether to log translations.
    pub translations: bool,
}

/// Writes strokes and translations to a log file.
#[derive(Debug, Default)]
pub struct StrokeLog {
    /// What to log and where.
    options: LogOptions,
    /// File, once something was logged.
    file: Option<File>,
    /// Whether writing failed, which ends the log until the options change.
    failed: bool,
    /// Why it failed, until a frontend takes it.
    error: Option<String>,
}

impl StrokeLog {
    /// Changes what to log and where.
    pub fn set_options(&mut self, options: LogOptions) {
        if options != self.options {
            *self = Self {
                options,
                ..Self::default()
            };
        }
    }

    /// Logs a [`Stroke`] with the [`Diff`] that it made.
    ///
    /// An error is reported once, as strokes matter more than their log.
    pub(crate) fn log(&mut self, layout: &StenoKeyboardLayout, stroke: Stroke, diff: &Diff) {
        let LogOptions {
            strokes,
            translations,
            ..
        } = self.options;
        if self.failed || !(strokes || translations) {
            return;
        }
        let mut lines = Vec::new();
        if strokes {
            lines.push(stroke_line(layout, stroke));
        }
        if translations {
            let undone = diff.undone.iter().map(|t| format!("*{}", translation(t)));
            lines.extend(undone.chain(diff.done.iter().map(translation)));
        }
        if let Err(e) = lines
            .iter()
            .try_for_each(|line| self.write(line, MAX_BYTES))
        {
            let error = format!("cannot log to {}: {e}", self.options.path.display());
            log::error!("{error}");
            self.failed = true;
            self.error = Some(error);
        }
    }

    /// Returns why writing failed, once.
    pub(crate) fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    /// Writes a line with the time, starting another file if it would reach a size in bytes.
    fn write(&mut self, line: &str, max: u64) -> io::Result<()> {
        let path = &self.options.path;
        let open = || OpenOptions::new().create(true).append(true).open(path);
        let mut file = match self.file.take() {
            Some(file) => file,
            None => open()?,
        };
        let line = format!(
            "{} {line}\n",
            ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S,%3f")
        );
        let size = file.metadata()?.len();
        if size > 0 && size + line.len() as u64 >= max {
            // Windows cannot rename an open file.
            drop(file);
            rotate(path)?;
            file = open()?;
        }
        file.write_all(line.as_bytes())?;
        self.file = Some(file);
        Ok(())
    }
}

/// Returns the path of a full log file, from 1 for the newest.
fn backup(path: &Path, n: usize) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{n}"));
    name.into()
}

/// Makes room for a new log file, dropping the oldest of the [`BACKUPS`].
fn rotate(path: &Path) -> io::Result<()> {
    for n in (1..BACKUPS).rev() {
        let old = backup(path, n);
        if old.exists() {
            fs::rename(old, backup(path, n + 1))?;
        }
    }
    fs::rename(path, backup(path, 1))
}

/// Returns a [`Stroke`] as Plover logs it.
fn stroke_line(layout: &StenoKeyboardLayout, stroke: Stroke) -> String {
    let steno = layout.canoncial_from_stroke(stroke);
    let undo = if steno == "*" { "*" } else { "" };
    let keys = layout
        .stroke_to_keys(stroke)
        .map(|key| format!("'{key}'"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{undo}Stroke({steno} : [{keys}])")
}

/// Returns a [`Translation`] as Plover logs it.
fn translation(translation: &Translation) -> String {
    let strokes = &translation.outline.0;
    let comma = if strokes.len() == 1 { "," } else { "" };
    let outline = strokes
        .iter()
        .map(|s| format!("'{s}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let text = match &translation.output {
        Some(Output::String(text)) => format!("\"{}\"", escape(text).replace('"', "\\\"")),
        None => "None".to_owned(),
    };
    format!("Translation(({outline}{comma}) : {text})")
}

/// Writes the lines of a paper tape to a new file in a directory, named by the time as Plover
/// suggests but with seconds, and returns its path.
///
/// Creates the directory if there is none.
///
/// # Errors
///
/// Returns an [`io::Error`] if the file exists, or if it or the directory cannot be written.
pub fn save_paper_tape<'a>(
    dir: &Path,
    lines: impl IntoIterator<Item = &'a str>,
) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let name = ZonedDateTime::now().strftime("steno-notes-%Y-%m-%d-%H-%M-%S.txt");
    let path = dir.join(name.to_string());
    let mut file = File::create_new(&path)?;
    for line in lines {
        writeln!(file, "{line}")?;
    }
    Ok(path)
}
