//! Drawing of the terminal frontend.

#[cfg(test)]
mod test;

use jiff::civil::Time;
use qlover::{
    EntryField,
    config::{
        DEFAULT_PLUGIN, DictionaryConfig, OLD_DEFAULT_PROFILE, Setting, SystemSource, shorten_home,
    },
    input::{self, DeviceRow, DeviceState, Health},
    model::{
        board::{BoardKey, KEY},
        entries::FoundEntry,
        keys::LetterWithSide,
        suggestions::Suggestion,
    },
    session::{DictionaryProblem, EntryError},
};
use ratatui::{
    Frame,
    crossterm::event::KeyCode,
    layout::{Constraint, Flex, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Padding, Paragraph},
};

use crate::app::{
    App, ENTRIES_SHOWN, Entry, EntryList, Input, KeyList, LogTab, PluginRow, Target, Window,
    folder_name, pressed_name,
};

/// Longest line of a note on a setting.
const NOTE_WIDTH: usize = 60;

/// Color of what is active. The terminal picks its shade, so that it suits the background.
const ACCENT: Color = Color::Cyan;

/// Color of texts on [`ACCENT`], which no theme changes, unlike the first 16.
const ON_ACCENT: Color = Color::Indexed(16);

/// Color of a key that is not pressed. As that of its letter, no theme changes it, so that the
/// letter shows on light terminals too.
const KEY_FACE: Color = Color::Indexed(240);

/// Color of the letter of a key that is not pressed.
const KEY_LETTER: Color = Color::Indexed(255);

/// Units of the board in a row. One in a column is a unit, so that a plain key with the gap around
/// it takes 4 columns and 2 rows.
const ROW: u16 = KEY / 2;

/// Narrowest screen with room for the board next to the log.
const WIDE: u16 = 84;

/// Narrowest log next to the board.
const LOG_WIDTH: u16 = 36;

/// Fewest rows for the suggestions and the log below the board.
const LISTS_HEIGHT: u16 = 11;

/// Most dictionaries listed next to the log.
const LISTED: usize = 6;

/// Widest window.
const WINDOW_WIDTH: u16 = 76;

/// Keys, their names for the bottom lines, or none to show them in the help only, and what they do.
const KEYS: &[(char, &str, &str)] = &[
    (
        'l',
        "Lookup",
        "look up the outlines of a text, or the text of an outline",
    ),
    (
        'f',
        "Edit entries",
        "find, change and remove dictionary entries",
    ),
    (
        'a',
        "Add translation",
        "add a translation, from the last stroke or word",
    ),
    (
        'd',
        "Dictionaries",
        "enable, add, rename, move and remove dictionaries",
    ),
    (
        'p',
        "Profiles",
        "switch, add, rename, move and remove profiles",
    ),
    ('i', "Devices", "list the devices, and turn them on and off"),
    (
        'k',
        "Keymap",
        "change the steno keys that the keys of a device press",
    ),
    (
        'u',
        "Plugins",
        "install, update and uninstall plugins, such as systems",
    ),
    ('e', "Settings", "change the settings of the profile"),
    ('s', "Suggestions", "show the outlines of the last words"),
    ('o', "Enable steno", "enable or disable steno, also ctrl+o"),
    ('v', "", "switch between the strokes and the messages"),
    ('t', "", "show strokes as a paper tape"),
    ('w', "", "save the strokes to a file"),
    ('m', "", "switch the chord mode"),
    ('g', "", "show or hide how to grant missing permissions"),
    ('c', "", "load another configuration folder"),
    ('?', "Keys", "show this help"),
    ('q', "Quit", "quit"),
];

/// Text on the screen, with what a click on it does.
type Item = (Line<'static>, Option<Target>);

/// Screen being drawn, with what is on it to act on.
struct Screen<'a, 'b> {
    /// Frame to draw on.
    frame: &'a mut Frame<'b>,
    /// What to act on, with its place.
    targets: Vec<(Rect, Target)>,
    /// What stands out as selected.
    focus: Option<Target>,
}

impl Screen<'_, '_> {
    /// Draws an item in an area, which is what a click acts on.
    fn item(&mut self, (line, target): Item, area: Rect) {
        let area = area.intersection(self.frame.area());
        if area.is_empty() {
            return;
        }
        let selected = target.is_some() && target == self.focus;
        self.frame.render_widget(highlight(line, selected), area);
        self.targets.extend(target.map(|t| (area, t)));
    }

    /// Draws items in the places that [`flow`] gave them, as far as an area goes.
    fn items(&mut self, items: Vec<(Rect, Item)>, area: Rect) {
        for (place, item) in items {
            let place = Rect {
                x: area.x + place.x,
                y: area.y + place.y,
                ..place
            };
            self.item(item, place.intersection(area));
        }
    }
}

/// Places items in lines of a width, each going to the next line as a whole if it does not fit.
///
/// Returns them with their places and the number of lines.
fn flow(items: Vec<Item>, width: u16) -> (Vec<(Rect, Item)>, u16) {
    let (mut x, mut y) = (0, 0);
    let place = |item: Item| {
        let item_width = u16::try_from(item.0.width()).unwrap_or(u16::MAX).min(width);
        if x > 0 && x + item_width > width {
            (x, y) = (0, y + 1);
        }
        let place = Rect::new(x, y, item_width, 1);
        x = place.right().saturating_add(ITEM_GAP);
        (place, item)
    };
    let placed = items.into_iter().map(place).collect::<Vec<_>>();
    (placed, y + 1)
}

/// Columns between items.
const ITEM_GAP: u16 = 2;

/// Draws the whole screen, and returns what is on it to act on.
pub(crate) fn draw(app: &App, frame: &mut Frame) -> Vec<(Rect, Target)> {
    let mut screen = Screen {
        frame,
        targets: Vec::new(),
        focus: app.focus.filter(|_| app.window.is_none()),
    };
    draw_screen(app, &mut screen);
    screen.targets
}

/// Draws the parts of the screen, from the top, and the open window over them.
fn draw_screen(app: &App, screen: &mut Screen) {
    let whole = screen.frame.area();
    let permissions = permission_lines(app, whole.width.into());
    let (header_items, header_height) = flow(header_items(app), whole.width);
    let (footer_items, footer_height) = flow(footer_items(), whole.width);
    let [header, banner, body, footer] = Layout::vertical([
        Constraint::Length(header_height),
        Constraint::Length(u16::try_from(permissions.len()).unwrap_or(u16::MAX)),
        Constraint::Fill(1),
        Constraint::Length(footer_height),
    ])
    .areas(whole);
    screen.items(header_items, header);
    for (line, row) in permissions.into_iter().zip(banner.rows()) {
        screen.item(line, row);
    }

    let board_width = app.board.width + 3;
    let board_height = app.board.height.div_ceil(ROW) + 3;
    if body.width >= WIDE.max(board_width + LOG_WIDTH) && body.height > board_height {
        let [side, log] =
            Layout::horizontal([Constraint::Length(board_width), Constraint::Fill(1)]).areas(body);
        let [board, dictionaries, suggestions] = Layout::vertical([
            Constraint::Length(board_height),
            Constraint::Length(dictionaries_height(app)),
            Constraint::Fill(1),
        ])
        .areas(side);
        draw_board(app, screen.frame, board);
        draw_dictionaries(app, screen, dictionaries);
        if app.show_suggestions {
            draw_suggestions(app, screen.frame, suggestions);
        }
        draw_log(app, screen, log);
        screen.items(footer_items, footer);
        draw_open_window(app, screen, body);
        return;
    }
    let mut rest = body;
    if body.width >= board_width && body.height >= board_height + LISTS_HEIGHT {
        let board;
        [board, rest] =
            Layout::vertical([Constraint::Length(board_height), Constraint::Fill(1)]).areas(body);
        draw_board(app, screen.frame, board);
    }
    let height = dictionaries_height(app);
    if rest.height >= height + LISTS_HEIGHT {
        let dictionaries;
        [dictionaries, rest] =
            Layout::vertical([Constraint::Length(height), Constraint::Fill(1)]).areas(rest);
        draw_dictionaries(app, screen, dictionaries);
    }
    if app.show_suggestions && rest.height >= LISTS_HEIGHT {
        let [suggestions, log] =
            Layout::vertical([Constraint::Percentage(35), Constraint::Fill(1)]).areas(rest);
        draw_suggestions(app, screen.frame, suggestions);
        draw_log(app, screen, log);
    } else {
        draw_log(app, screen, rest);
    }
    screen.items(footer_items, footer);
    draw_open_window(app, screen, body);
}

/// Returns the permissions that qlover lacks, with how to grant them, as lines cut to a width.
fn permission_lines(app: &App, width: usize) -> Vec<Item> {
    let mut lines = Vec::new();
    for permission in app.shown_permissions() {
        lines.extend(split(&permission.to_string(), width).map(Stylize::red));
        lines.extend(split(permission.advice(), width));
        if let Some(command) = permission.command() {
            lines.extend(split(&command, width).map(Stylize::bold));
        }
        lines.push(Line::from("documentation:"));
        lines.extend(split(&permission.guide(), width));
    }
    let mut lines = lines.into_iter().map(|l| (l, None)).collect::<Vec<_>>();
    if !lines.is_empty() {
        let hide = Line::from("press g to hide this").dim();
        lines.push((hide, Some(Target::Command('g'))));
    }
    lines
}

/// Splits a text into lines of at most a number of characters, between words.
fn words(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::<String>::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// Splits a text into lines of a number of characters.
fn split(text: &str, width: usize) -> impl Iterator<Item = Line<'static>> {
    let chars = text.chars().collect::<Vec<_>>();
    let lines = chars.chunks(width.max(1)).map(String::from_iter);
    lines.map(Line::from).collect::<Vec<_>>().into_iter()
}

/// Draws the open window, if any, in the middle of an area.
fn draw_open_window(app: &App, screen: &mut Screen, area: Rect) {
    if let Some(window) = &app.window {
        draw_window(app, window, screen, area);
    }
}

/// Returns a rounded box with a title.
fn panel(title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(Color::DarkGray))
        .title(Line::from(format!(" {title} ")).fg(ACCENT).bold())
}

/// Returns text on a colored background.
fn badge(text: &str, color: Color) -> Span<'static> {
    format!(" {text} ").fg(ON_ACCENT).bg(color).bold()
}

/// Returns a switch that is on or off.
fn switch(on: bool, label: &str) -> Line<'static> {
    let mark = if on { "[x]".green() } else { "[ ]".yellow() };
    Line::from(vec![mark, format!(" {label}").into()])
}

/// Returns the profile, whether steno is enabled and the connection.
fn header_items(app: &App) -> Vec<Item> {
    let connection = match app.connection() {
        (devices, Health::Connected) => format!("● {devices}").green(),
        (reason, Health::Waiting) => format!("○ {reason}").yellow(),
        (reason, Health::Failed) => format!("○ {reason}").red(),
    };
    let named = |label: &'static str, value: &str| {
        Line::from(vec![label.dim(), " ".into(), value.to_owned().bold()])
    };
    let mut items = vec![
        (badge("Qlover", ACCENT).into(), None),
        (
            named("Profile", app.session.profile_name()),
            Some(Target::Profile),
        ),
        (
            switch(app.engine.output_enabled(), "Enable steno"),
            Some(Target::Steno),
        ),
    ];
    if app.session.system_problem().is_some() {
        let system = app.session.system_name();
        let line = Line::from(system_status(app, system)).red();
        items.push((line, Some(Target::Command('e'))));
    }
    if !app.missing_permissions().is_empty() && app.shown_permissions().is_empty() {
        let missing = Line::from("Permission missing (g)").red();
        items.push((missing, Some(Target::Command('g'))));
    }
    items.push((connection.into(), Some(Target::Status)));
    items
}

/// Returns the name of a system, with whether it could not be read if it is the one in use.
fn system_status(app: &App, system: &SystemSource) -> String {
    match app.session.system_problem() {
        Some((status, _)) if system == app.session.system_name() => format!("{system} ({status})"),
        _ => system.to_string(),
    }
}

/// Returns the value of a setting, with whether it could not be read.
fn setting_value(app: &App, setting: &Setting) -> String {
    match setting {
        Setting::System(system) => system_status(app, system),
        _ => setting.to_string(),
    }
}

/// Returns the keys with their names.
fn footer_items() -> Vec<Item> {
    let named = KEYS.iter().filter(|k| !k.1.is_empty());
    let item = |&(key, name, _): &(char, &str, &'static str)| {
        let key_name = Span::from(key.to_string()).fg(ACCENT).bold();
        let line = Line::from(vec![key_name, format!(" {name}").dim()]);
        (line, Some(Target::Command(key)))
    };
    named.map(item).collect()
}

/// Draws the keys of the system, with those of the last stroke lit, and its translation below.
fn draw_board(app: &App, frame: &mut Frame, area: Rect) {
    let block = panel(app.session.board_shape().label());
    let [inner, last_stroke] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(block.inner(area));
    frame.render_widget(block, area);
    let line = match &app.last_stroke {
        Some((stroke, translation)) => Line::from(vec![
            stroke.clone().fg(ACCENT).bold(),
            format!("  {translation}").into(),
        ]),
        None => Line::from("stroke something").dim(),
    };
    frame.render_widget(line.centered(), last_stroke);
    let margin = inner.width.saturating_sub(app.board.width + 1) / 2;
    let pressed = app.paper.chars().map(|c| c != ' ').collect::<Vec<_>>();
    for &BoardKey {
        index,
        letter,
        place,
    } in &app.board.keys
    {
        let pressed = index.is_some_and(|i| pressed.get(i) == Some(&true));
        let key = Rect {
            x: inner.x + margin + 1 + place.x,
            y: inner.y + place.y / ROW,
            width: place.width - 1,
            height: place.height / ROW,
        }
        .intersection(inner);
        if key.is_empty() {
            continue;
        }
        let (color, text) = if pressed {
            (ACCENT, ON_ACCENT)
        } else {
            (KEY_FACE, KEY_LETTER)
        };
        // The last row is half a cell high, which leaves a gap of half a cell.
        let face = Rect {
            height: key.height - 1,
            ..key
        };
        frame.render_widget(Block::new().bg(color), face);
        let middle = Rect {
            y: face.y + face.height / 2,
            height: 1.min(face.height),
            ..face
        };
        let label = Line::from(letter.to_string()).fg(text).bold().centered();
        frame.render_widget(label, middle);
        let edge = Rect {
            y: face.bottom(),
            height: 1,
            ..key
        };
        frame.render_widget(Line::from("▀".repeat(edge.width.into())).fg(color), edge);
    }
}

/// Returns a line with a suggested text and its outlines, the shortest one standing out.
fn suggestion_line(suggestion: &Suggestion) -> Line<'static> {
    let mut spans = vec![suggestion.text.trim_end().to_owned().bold(), "  ".into()];
    for (i, outline) in suggestion.outlines.iter().enumerate() {
        let outline = outline.to_string();
        spans.push(if i == 0 {
            outline.fg(ACCENT)
        } else {
            format!("  {outline}").dim()
        });
    }
    if suggestion.outlines.is_empty() {
        spans.push("no outlines".dim());
    }
    Line::from(spans)
}

/// Returns the rows that [`draw_dictionaries`] takes.
fn dictionaries_height(app: &App) -> u16 {
    let lines = app.session.dictionaries().len().clamp(1, LISTED + 1);
    lines as u16 + 2
}

/// Draws the first dictionaries, with how many others there are.
fn draw_dictionaries(app: &App, screen: &mut Screen, area: Rect) {
    let block = panel("Dictionaries").padding(Padding::horizontal(1));
    let inner = block.inner(area);
    screen.frame.render_widget(block, area);
    let mut lines = dictionary_lines(app);
    let others = lines.len().saturating_sub(LISTED);
    if others > 1 {
        lines.truncate(LISTED);
    }
    let shown = lines.len();
    for ((i, line), row) in lines.into_iter().enumerate().zip(inner.rows()) {
        draw_dictionary(line, i, Target::Dictionary(i), screen, row);
    }
    let rest = inner.rows().nth(shown);
    if let Some(row) = rest.filter(|_| others > 1 || shown == 0) {
        let (text, target) = if shown == 0 {
            ("no dictionaries".to_owned(), Target::Command('d'))
        } else {
            (format!("and {others} others"), Target::Dictionary(LISTED))
        };
        screen.item((Line::from(text).dim(), Some(target)), row);
    }
}

/// Draws a line of [`dictionary_lines`], its mark being the switch of the dictionary.
fn draw_dictionary(
    mut line: Line<'static>,
    index: usize,
    target: Target,
    screen: &mut Screen,
    row: Rect,
) {
    let name = line.spans.split_off(1);
    let [mark, rest] =
        Layout::horizontal([Constraint::Length(MARK), Constraint::Fill(1)]).areas(row);
    screen.item((line, Some(Target::ToggleDictionary(index))), mark);
    screen.item((Line::from(name), Some(target)), rest);
}

/// Columns of the mark before a dictionary.
const MARK: u16 = 2;

/// Returns what is wrong with each dictionary, if anything.
fn dictionary_problems(app: &App) -> Vec<Option<DictionaryProblem>> {
    let dictionaries = app.session.dictionaries().iter();
    dictionaries
        .map(|d| app.session.dictionary_problem(&d.source))
        .collect()
}

/// Returns a line for each dictionary, with whether it is enabled, its number of entries and in
/// short what is wrong with it.
fn dictionary_lines(app: &App) -> Vec<Line<'static>> {
    let problems = dictionary_problems(app);
    let line = |(i, d): (usize, &DictionaryConfig)| {
        let stack = &app.engine.dictionaries().stack;
        let entries = stack.get(i).map_or(0, |d| d.len());
        let name = app.dictionary_name(i);
        let (mark, name) = if d.enabled {
            ("● ".green(), name.into())
        } else {
            ("○ ".dim(), name.dim())
        };
        let mut line = Line::from(vec![mark, name]);
        let problem = problems[i].as_ref();
        if problem.is_none_or(|p| !p.is_whole) {
            line.push_span(format!("  {entries} entries").dim());
        }
        if let Some(problem) = problem {
            let text = format!("  {}", problem.short);
            line.push_span(if problem.is_whole {
                text.red()
            } else {
                text.yellow()
            });
        }
        line
    };
    app.session
        .dictionaries()
        .iter()
        .enumerate()
        .map(line)
        .collect()
}

/// Draws the outlines of the last words.
fn draw_suggestions(app: &App, frame: &mut Frame, area: Rect) {
    let block = panel("Suggestions").padding(Padding::horizontal(1));
    let lines = if app.suggestions.is_empty() {
        vec![Line::from("outlines of your last words show here").dim()]
    } else {
        app.suggestions.iter().map(suggestion_line).collect()
    };
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// Draws the tabs of the log on its top border, and what the strokes have next to them.
fn draw_log_tabs(app: &App, screen: &mut Screen, area: Rect) {
    let tab = |tab, name: String, error: bool| {
        let name = Line::from(name);
        let line = if app.log_tab == tab {
            name.fg(ACCENT).bold()
        } else if error {
            name.red()
        } else {
            name.dim()
        };
        (line, Some(Target::Log(tab)))
    };
    let messages = match app.unread_errors {
        0 => " Messages ".to_owned(),
        errors => format!(" Messages ({errors}) "),
    };
    let mut left = area.x + 1;
    let mut right = area.right().saturating_sub(1);
    for item in [
        tab(LogTab::Strokes, " Strokes ".to_owned(), false),
        tab(LogTab::Messages, messages, app.unread_errors > 0),
    ] {
        let width = (item.0.width() as u16).min(right.saturating_sub(left));
        screen.item(item, Rect::new(left, area.y, width, 1));
        left += width;
    }
    if app.log_tab == LogTab::Messages {
        return;
    }
    let mut paper_tape = switch(app.paper_tape, "paper tape ");
    paper_tape.spans.insert(0, " ".into());
    // The items go from the right, so the last ones are left out without space.
    for item in [
        (Line::from(" Save "), Some(Target::SaveStrokes)),
        (paper_tape, Some(Target::PaperTape)),
        (Line::from(format!(" {} strokes ", app.strokes)).dim(), None),
    ] {
        let width = item.0.width() as u16;
        if left + width > right {
            return;
        }
        right -= width;
        screen.item(item, Rect::new(right, area.y, width, 1));
    }
}

/// Draws the newest lines that fit of a tab of the log.
fn draw_log(app: &App, screen: &mut Screen, area: Rect) {
    let border = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(Color::DarkGray))
        .padding(Padding::horizontal(1));
    let mut inner = border.inner(area);
    screen.frame.render_widget(border, area);
    if area.width > 2 && area.height > 0 {
        draw_log_tabs(app, screen, area);
    }
    let lines = if app.log_tab == LogTab::Messages {
        let skip = app.messages.len().saturating_sub(inner.height.into());
        let line = |(time, entry): &(_, Entry)| {
            let mut line = log_line(entry, false, false);
            line.spans.insert(0, message_time(*time).dim());
            line
        };
        app.messages.iter().skip(skip).map(line).collect()
    } else {
        if app.paper_tape && inner.height > 0 {
            let header = Rect { height: 1, ..inner };
            let keys = app.session.layout().paper_tape_header();
            let keys = Line::from(keys).dim().underlined();
            screen.frame.render_widget(keys, header);
            inner.y += 1;
            inner.height -= 1;
        }
        let skip = app.chords.len().saturating_sub(inner.height.into());
        let newest = app.chords.len().saturating_sub(1);
        let lines = app.chords.iter().enumerate().skip(skip);
        lines
            .map(|(i, entry)| log_line(entry, app.paper_tape, i == newest))
            .collect::<Vec<_>>()
    };
    screen.frame.render_widget(Paragraph::new(lines), inner);
}

/// Returns the time before a message.
fn message_time(time: Time) -> String {
    time.strftime("%H:%M:%S  ").to_string()
}

/// Renders a log entry, with strokes in steno notation or as the paper tape.
fn log_line(entry: &Entry, paper_tape: bool, newest: bool) -> Line<'static> {
    match entry {
        Entry::Stroke {
            stroke,
            paper,
            output,
        } => {
            let stroke = if paper_tape {
                paper.clone()
            } else {
                format!("{stroke:<12}")
            };
            let mut style = Style::new().fg(ACCENT);
            if newest {
                style = style.add_modifier(Modifier::BOLD);
            }
            Line::from(vec![
                Span::styled(stroke, style),
                "  ".into(),
                output.clone().into(),
            ])
        }
        Entry::NotTranslated(message) => Line::from(message.clone()).dim(),
        Entry::Message(message) => Line::from(vec!["• ".fg(ACCENT), message.clone().dim()]),
        Entry::Error(message) => Line::from(format!("✗ {message}").red()),
    }
}

/// Returns a line of a list, on the color of what is active if it is the selected one.
///
/// Its texts lose their own colors then, which the background may hide.
fn highlight(line: Line<'static>, selected: bool) -> Line<'static> {
    if !selected {
        return line;
    }
    let style = Style::new().fg(ON_ACCENT).bg(ACCENT).not_dim();
    let spans = line.spans.into_iter().map(|span| span.patch_style(style));
    Line::from_iter(spans)
}

/// Returns a line with a text being typed, after its label.
fn input_line(label: &str, input: &Input, focused: bool) -> Line<'static> {
    let text = Span::from(input.text.clone()).bold();
    let label = format!("{label:<9}");
    Line::from(vec![
        if focused {
            label.fg(ACCENT)
        } else {
            label.dim()
        },
        if focused && input.selected {
            text.fg(ON_ACCENT).bg(ACCENT)
        } else {
            text
        },
        if focused { "▏".fg(ACCENT) } else { "".into() },
    ])
}

/// Returns a text cut to a number of characters, or filled up to it.
fn fit(text: &str, width: usize) -> String {
    if text.chars().count() > width {
        let cut = text.chars().take(width - 1);
        cut.chain(['…']).collect()
    } else {
        format!("{text:<width$}")
    }
}

/// Returns the lines of a list of entries, with the filter above it.
fn entry_lines(app: &App, list: &EntryList) -> Vec<Item> {
    let line = |(i, entry): (usize, &FoundEntry)| {
        let line = Line::from(vec![
            fit(&entry.text, 26).into(),
            "  ".into(),
            fit(&entry.outline.to_string(), 20).fg(ACCENT),
            "  ".into(),
            app.dictionary_name(entry.dictionary).dim(),
        ]);
        (highlight(line, i == list.selected), Some(Target::Row(i)))
    };
    let mut lines = vec![
        field_line(EntryField::Text, &list.text, list.field),
        field_line(EntryField::Outline, &list.outline, list.field),
        text_line(""),
    ];
    let first = list.selected / ENTRIES_SHOWN * ENTRIES_SHOWN;
    let page = list.found.iter().enumerate().skip(first);
    lines.extend(page.take(ENTRIES_SHOWN).map(line));
    if list.dictionary.is_some() && list.count > ENTRIES_SHOWN {
        let last = (first + ENTRIES_SHOWN).min(list.count);
        lines.push(text_line(&format!(
            "{}–{last} of {}",
            first + 1,
            list.count
        )));
    } else if list.dictionary.is_none() && list.filter().is_blank() {
        lines.push(text_line("type how a text or an outline starts"));
    } else if list.count == 0 {
        lines.push(text_line("no entries"));
    } else if list.count > list.found.len() {
        let others = list.count - list.found.len();
        lines.push(text_line(&format!("and {others} others")));
    }
    lines
}

/// Returns the lines of the plugins, with more on the selected one and what runs below them.
fn plugin_lines(app: &App, selected: usize) -> Vec<Item> {
    let rows = app.plugin_rows();
    let reason = |row: &PluginRow| match row {
        PluginRow::Broken { error, .. } => words(error, NOTE_WIDTH),
        PluginRow::Plugin { dir, .. } => words(&shorten_home(dir), NOTE_WIDTH),
        PluginRow::Source { description, .. } => words(description, NOTE_WIDTH),
    };
    let mut reasons = rows.iter().map(reason).collect::<Vec<_>>();
    // Every reason takes the height of the longest one, so that the window does not move.
    let height = reasons.iter().map(Vec::len).max().unwrap_or(0);
    let line = |(i, row): (usize, PluginRow)| {
        let line = match row {
            PluginRow::Broken { dir, error } => {
                let name = dir.as_deref().map_or(error, folder_name);
                Line::from(vec![name.bold(), "  not loaded".red()])
            }
            PluginRow::Plugin { dir, has } => {
                Line::from(vec![folder_name(&dir).bold(), format!("  {has}").dim()])
            }
            PluginRow::Source {
                name,
                description,
                fetched,
                ..
            } => {
                let mut line = switch(fetched, &name);
                line.spans.insert(0, "  ".into());
                line.push_span(format!("  {description}").dim());
                line
            }
        };
        (highlight(line, i == selected), Some(Target::Row(i)))
    };
    let mut lines = rows.into_iter().enumerate().map(line).collect::<Vec<_>>();
    if lines.is_empty() {
        lines.push(text_line("no plugins"));
    } else {
        let mut reason = if selected < reasons.len() {
            reasons.swap_remove(selected)
        } else {
            Vec::new()
        };
        reason.resize(height, String::new());
        lines.push(text_line(""));
        lines.extend(reason.iter().map(|line| text_line(line)));
    }
    if let Some((command, name)) = app.plugin_command() {
        let line = Line::from(format!("running: {command} {name}…")).yellow();
        lines.push((line, None));
    }
    lines
}

/// Returns the lines of the keys of a kind of device, with what they press.
fn key_lines(app: &App, list: &KeyList) -> Vec<Item> {
    let KeyList {
        keymaps,
        machine,
        selected,
    } = list;
    let (device_keys, of_system) = (keymaps.device_keys(*machine), keymaps.system_keys(*machine));
    let line = |(i, (bit, name)): (usize, (usize, String))| {
        let (key, default) = (device_keys.get(bit), of_system.get(bit));
        let mut line = Line::from(vec![format!("{name:<9}").into(), pressed_name(key).bold()]);
        if key != default {
            line.push_span(format!("  instead of {}", pressed_name(default)).fg(ACCENT));
        }
        (highlight(line, i == *selected), Some(Target::Row(i)))
    };
    let system = keymaps.system();
    let mut name = system_status(app, system);
    if system == app.session.system_name() {
        name.push_str(", in use");
    }
    let named = |label: &str, value: String, key| {
        let line = Line::from(vec![format!("{label:<9}").dim(), value.into()]);
        (line, Some(Target::Key(key)))
    };
    let mut lines = vec![
        named("Protocol", machine.label().to_owned(), KeyCode::Tab),
        named("System", name, KeyCode::Char('s')),
        text_line(""),
    ];
    lines.extend(list.keys().into_iter().enumerate().map(line));
    lines
}

/// Returns a line that only informs.
fn text_line(text: &str) -> Item {
    (Line::from(text.to_owned()).dim(), None)
}

/// Returns the line of a field of an entry, given the field in focus.
fn field_line(field: EntryField, input: &Input, focused: EntryField) -> Item {
    let label = match field {
        EntryField::Outline => "Outline",
        EntryField::Text => "Text",
    };
    let line = input_line(label, input, field == focused);
    (line, Some(Target::Field(field)))
}

/// Returns the fields of an entry, each with what is known of it below.
fn entry_fields(app: &App, outline: &Input, text: &Input, focused: EntryField) -> Vec<Item> {
    let (outline_info, text_info) = app.engine.describe_entry(&outline.text, &text.text);
    vec![
        field_line(EntryField::Text, text, focused),
        text_line(&format!("{:9}{text_info}", "")),
        field_line(EntryField::Outline, outline, focused),
        text_line(&format!("{:9}{outline_info}", "")),
    ]
}

/// Name of a key that a window takes, with what it does.
type Hint = (&'static str, &'static str, Target);

/// Content of a window.
struct Content {
    /// Title.
    title: String,
    /// Lines, with what a click on each does.
    lines: Vec<Item>,
    /// Keys that it takes.
    hints: Vec<Hint>,
}

/// Hint of the key that closes a window.
const CLOSE: Hint = ("esc", "close", Target::Key(KeyCode::Esc));

/// Hint of the key that goes back to the window before.
const BACK: Hint = ("esc", "back", Target::Key(KeyCode::Esc));

/// Hint of the key that undoes the last change of the dictionaries.
const UNDO: Hint = ("^z", "undo", Target::Control('z'));

/// Hint of the key that does the last undone change of the dictionaries again.
const REDO: Hint = ("^y", "redo", Target::Control('y'));

/// Hint of the key that goes to the other field.
const FIELD: Hint = ("tab", "field", Target::Key(KeyCode::Tab));

/// Returns the hint of the enter key.
fn enter(what: &'static str) -> Hint {
    ("enter", what, Target::Key(KeyCode::Enter))
}

/// Returns the lines of the places to install the plugin of the welcome into, which are also those
/// of the settings, and what to know about the one not in use.
fn portable_lines(app: &App) -> Vec<Item> {
    let other = app.other_place();
    let mut lines = vec![
        text_line(""),
        (
            Line::from(format!("Install {DEFAULT_PLUGIN}")).fg(ACCENT),
            None,
        ),
    ];
    for (choice, name, key) in [
        (false, "In my user folder", KeyCode::Up),
        (true, "Next to Qlover (portable)", KeyCode::Down),
    ] {
        let is_other = choice == other.portable;
        let can_pick = !is_other || other.available;
        let target = can_pick.then_some(Target::Key(key));
        let mark = if is_other { "○" } else { "●" };
        let line = Line::from(format!("{mark} {name}"));
        lines.push((if can_pick { line } else { line.dim() }, target));
        let folders = (app.portable_folders)(choice);
        let folders = folders.iter().map(|folder| shorten_home(folder));
        let note = other.note.filter(|_| is_other).map(str::to_owned);
        for text in folders.chain(note) {
            let parts = split(&text, NOTE_WIDTH);
            let indented = parts.map(|part| (Line::from(format!("  {part}")).dim(), target));
            lines.extend(indented);
        }
    }
    lines.push(text_line("Your settings are kept there too."));
    lines
}

/// Returns the hint of a letter.
fn letter(key: &'static str, c: char, what: &'static str) -> Hint {
    (key, what, Target::Key(KeyCode::Char(c)))
}

/// Returns the content of a window.
fn window_content(app: &App, window: &Window) -> Content {
    let named;
    let (title, lines, hints): (&str, _, Vec<Hint>) = match window {
        Window::Help => {
            let line = |&(key, _, what): &(char, &str, &'static str)| {
                let key_name = format!("{key:<4}").fg(ACCENT).bold();
                let line = Line::from(vec![key_name, what.into()]);
                (line, Some(Target::Command(key)))
            };
            // The help leaves out its own key, to fit on a small terminal.
            let keys = KEYS.iter().filter(|key| key.0 != '?');
            let mut lines = Vec::new();
            if app.session.inputs().keyboard {
                let hint = "Hold shift for these, as other letters are strokes until ctrl+o.";
                lines.push((Line::from(hint).yellow(), None));
            }
            lines.extend(keys.map(line));
            let title = concat!(
                "Keys of Qlover ",
                env!("CARGO_PKG_VERSION"),
                ", also tab, arrows and enter"
            );
            (title, lines, vec![("any key", "close", CLOSE.2)])
        }
        Window::Lookup {
            outline,
            text,
            field,
        } => {
            let (typed, nothing) = match field {
                EntryField::Outline => (outline, "no text"),
                EntryField::Text => (text, "no outlines"),
            };
            let mut lines = vec![
                field_line(EntryField::Text, text, *field),
                field_line(EntryField::Outline, outline, *field),
                text_line(""),
            ];
            let found = app.engine.look_up(*field, &typed.text);
            if found.is_empty() && !typed.text.is_empty() {
                lines.push(text_line(nothing));
            }
            lines.extend(found.iter().map(|s| (suggestion_line(s), None)));
            ("Lookup", lines, vec![FIELD, CLOSE])
        }
        Window::AddTranslation {
            outline,
            text,
            field,
            target,
        } => {
            let target = match app.session.writable().get(*target) {
                Some(&(i, _)) => app.dictionary_name(i).into(),
                None => EntryError::NoDictionary.to_string().red(),
            };
            let mut lines = entry_fields(app, outline, text, *field);
            let next = Target::Key(KeyCode::Down);
            let line = Line::from(vec![format!("{:<9}", "Add to").dim(), target]);
            lines.push((line, Some(next)));
            let hints = vec![
                FIELD,
                ("↑↓", "dictionary", Target::Key(KeyCode::Down)),
                enter("add"),
                ("esc", "cancel", CLOSE.2),
            ];
            ("Add translation", lines, hints)
        }
        Window::Entries(list) => {
            let mut hints = vec![
                FIELD,
                enter("edit"),
                ("^x", "remove", Target::Control('x')),
                UNDO,
                REDO,
            ];
            let title = if let Some(dictionary) = &list.dictionary {
                hints.push(("pgdn", "next page", Target::Key(KeyCode::PageDown)));
                hints.push(BACK);
                named = format!("Entries of {}", app.session.short_name(dictionary));
                &named
            } else {
                hints.push(CLOSE);
                "Edit entries"
            };
            (title, entry_lines(app, list), hints)
        }
        Window::EditEntry {
            list,
            outline,
            text,
            field,
        } => {
            let dictionary = app.dictionary_name(list.found[list.selected].dictionary);
            let mut lines = entry_fields(app, outline, text, *field);
            let line = vec![format!("{:<9}", "In").dim(), dictionary.into()];
            lines.push((Line::from(line), None));
            ("Edit entry", lines, vec![FIELD, enter("save"), BACK])
        }
        Window::Dictionaries { selected } => {
            let lines = dictionary_lines(app).into_iter().enumerate();
            let line = |(i, line)| (highlight(line, i == *selected), Some(Target::Row(i)));
            let mut lines = lines.map(line).collect::<Vec<_>>();
            if lines.is_empty() {
                lines.push(text_line("no dictionaries"));
            }
            let problems = dictionary_problems(app).into_iter();
            let reasons = problems
                .map(|p| p.map_or_else(Vec::new, |p| words(&p.why, NOTE_WIDTH)))
                .collect::<Vec<_>>();
            // Every reason takes the height of the longest one, so that the window does not move.
            let height = reasons.iter().map(Vec::len).max().unwrap_or(0);
            if height > 0 {
                let mut reason = reasons.get(*selected).cloned().unwrap_or_default();
                reason.resize(height, String::new());
                lines.push(text_line(""));
                lines.extend(reason.iter().map(|line| text_line(line)));
            }
            let hints = vec![
                letter("space", ' ', "on/off"),
                letter("K", 'K', "move up"),
                letter("J", 'J', "move down"),
                letter("v", 'v', "view"),
                letter("a", 'a', "add"),
                letter("i", 'i', "insert above"),
                letter("n", 'n', "new"),
                letter("r", 'r', "rename"),
                letter("x", 'x', "remove"),
                UNDO,
                REDO,
                CLOSE,
            ];
            ("Dictionaries, the first wins", lines, hints)
        }
        Window::Keymap(list) => {
            let mut hints = vec![
                enter("pick"),
                letter("x", 'x', "default"),
                ("tab", "protocol", Target::Key(KeyCode::Tab)),
                letter("s", 's', "system"),
            ];
            if list.keymaps.is_changed(list.machine) {
                hints.push(letter("r", 'r', "reset"));
            }
            hints.push(CLOSE);
            ("Keymap", key_lines(app, list), hints)
        }
        Window::Plugins { selected } => {
            let hints = vec![
                letter("a", 'a', "install"),
                letter("u", 'u', "update"),
                letter("U", 'U', "update all"),
                letter("r", 'r', "reinstall"),
                letter("x", 'x', "uninstall"),
                letter("space", ' ', "source on/off"),
                letter("l", 'l', "reload"),
                CLOSE,
            ];
            ("Plugins", plugin_lines(app, *selected), hints)
        }
        Window::InstallPlugin(url) => {
            let lines = vec![
                (input_line("URL", url, true), None),
                text_line("of the git repository of the plugin"),
            ];
            ("Install plugin", lines, vec![enter("install"), BACK])
        }
        Window::ReplacePlugin { dir, .. } => {
            let name = folder_name(dir);
            let lines = vec![
                (Line::from(format!("Replace {name} with a new copy?")), None),
                text_line("Changes in its folder are lost:"),
                text_line(&shorten_home(dir)),
            ];
            ("Reinstall plugin", lines, vec![enter("replace"), BACK])
        }
        Window::UninstallPlugin(dir) => {
            let mut lines = vec![(Line::from(format!("Uninstall {}?", folder_name(dir))), None)];
            if app.session.has_system_in(dir) {
                let system = app.session.system_name();
                let line = format!("The system in use, {system}, comes from it.");
                lines.push((Line::from(line).yellow(), None));
            }
            lines.push(text_line(
                "Its folder is deleted, and changes in it are lost:",
            ));
            lines.push(text_line(&shorten_home(dir)));
            ("Uninstall plugin", lines, vec![enter("uninstall"), BACK])
        }
        Window::Welcome => {
            let mut lines = vec![
                (
                    Line::from("Qlover needs a steno system to translate strokes."),
                    None,
                ),
                (
                    Line::from(format!("{DEFAULT_PLUGIN} has some to get started.")),
                    None,
                ),
                text_line("u can install it later"),
            ];
            lines.extend(portable_lines(app));
            let mut hints = vec![enter("install")];
            let other = app.other_place();
            if other.available {
                let key = if other.portable {
                    KeyCode::Down
                } else {
                    KeyCode::Up
                };
                hints.push(("↑↓", "choose the place", Target::Key(key)));
            }
            hints.push(("esc", "dismiss", CLOSE.2));
            ("Welcome to Qlover!", lines, hints)
        }
        Window::PickKey { list, selected } => {
            let (bit, name) = &list.keys()[list.selected];
            let current = list.keymaps.device_keys(list.machine).get(*bit);
            let default = list.keymaps.system_keys(list.machine).get(*bit);
            let line = |(i, key): (usize, Option<LetterWithSide>)| {
                let mark = if key == current {
                    "● ".green()
                } else {
                    "  ".into()
                };
                let key_name = pressed_name(key);
                let line = Line::from(vec![
                    mark,
                    if key == default {
                        key_name.fg(ACCENT)
                    } else {
                        key_name.into()
                    },
                ]);
                (highlight(line, i == *selected), Some(Target::Row(i)))
            };
            let lines = list.choices().into_iter().enumerate().map(line).collect();
            named = format!("{} key {name} presses", list.machine.label());
            (&named, lines, vec![enter("use"), BACK])
        }
        Window::ResetKeymap(list) => {
            let machine = list.machine.label();
            let system = list.keymaps.system();
            let lines = vec![
                (Line::from(format!("Reset the {machine} keymap?")), None),
                text_line("Your changes are lost, in every profile with the system"),
                text_line(&format!("{system}. This cannot be undone.")),
            ];
            ("Reset keymap", lines, vec![enter("reset"), BACK])
        }
        Window::Settings { selected } => {
            let line = |(i, setting): (usize, Setting)| {
                let line = Line::from(vec![
                    format!("{:<34}", setting.label()).into(),
                    setting_value(app, &setting).fg(ACCENT),
                ]);
                (highlight(line, i == *selected), Some(Target::Row(i)))
            };
            let profile = app.session.profile_name().to_owned();
            let profile = Line::from(vec![format!("{:<34}", "Profile").dim(), profile.bold()]);
            let settings = app.session.settings();
            let why = app.session.system_problem().map(|(_, why)| why);
            let note = match settings.get(*selected) {
                Some(Setting::System(_)) if why.is_some() => why.as_deref(),
                setting => setting.and_then(Setting::note),
            };
            // It keeps its place without a note, so that the window does not move.
            let mut notes = words(note.unwrap_or_default(), NOTE_WIDTH);
            notes.resize(notes.len().max(2), String::new());
            let lines = [(profile, Some(Target::Profile)), text_line("")]
                .into_iter()
                .chain(settings.into_iter().enumerate().map(line))
                .chain(notes.iter().map(|note| text_line(note)));
            let hints = vec![
                ("↑", "up", Target::Key(KeyCode::Up)),
                ("↓", "down", Target::Key(KeyCode::Down)),
                ("←", "less", Target::Key(KeyCode::Left)),
                ("→", "more", Target::Key(KeyCode::Right)),
                enter("change"),
                CLOSE,
            ];
            ("Settings", lines.collect(), hints)
        }
        Window::Choices {
            choices,
            selected,
            from_settings,
        } => {
            let settings = app.session.settings();
            let line = |(i, choice): (usize, &Setting)| {
                let current = settings.contains(choice);
                let mark = if current { "● ".green() } else { "  ".into() };
                let line = Line::from(vec![mark, setting_value(app, choice).into()]);
                (highlight(line, i == *selected), Some(Target::Row(i)))
            };
            let lines = choices.iter().enumerate().map(line).collect();
            let leave = if *from_settings { BACK } else { CLOSE };
            (choices[0].label(), lines, vec![enter("use"), leave])
        }
        Window::Profiles { selected } => {
            let config = app.session.config();
            let default = config.profile_name(None);
            let is_only = config.profile_names().len() == 1;
            let line = |(i, name): (usize, &str)| {
                let current = name == app.session.profile_name();
                let line = Line::from(vec![
                    if current { "● ".green() } else { "  ".into() },
                    name.to_owned().into(),
                    // The note would only repeat the name, or tell nothing without others.
                    if name == default && name != OLD_DEFAULT_PROFILE && !is_only {
                        "  (default)".dim()
                    } else {
                        "".into()
                    },
                ]);
                (highlight(line, i == *selected), Some(Target::Row(i)))
            };
            let lines = config.profile_names().into_iter().enumerate().map(line);
            let hints = vec![
                enter("switch"),
                letter("s", 's', "make default"),
                letter("n", 'n', "new"),
                letter("c", 'c', "clone"),
                letter("r", 'r', "rename"),
                letter("K", 'K', "move up"),
                letter("J", 'J', "move down"),
                letter("x", 'x', "remove"),
                CLOSE,
            ];
            ("Profiles", lines.collect(), hints)
        }
        Window::NewProfile { name, copy } => {
            let start = if *copy {
                format!("a clone of {}", app.session.profile_name())
            } else {
                "a profile with the default settings".to_owned()
            };
            let lines = vec![(input_line("Name", name, true), None), text_line(&start)];
            ("New profile", lines, vec![enter("add"), BACK])
        }
        Window::RenameProfile { profile, name } => {
            let lines = vec![
                (input_line("Name", name, true), None),
                text_line(&format!("another name for {profile}")),
            ];
            ("Rename profile", lines, vec![enter("rename"), BACK])
        }
        Window::RemoveProfile(name) => {
            let lines = vec![
                (
                    Line::from(vec!["Remove ".into(), name.clone().bold(), "?".into()]),
                    None,
                ),
                text_line("Its settings are lost. This cannot be undone."),
            ];
            ("Remove profile", lines, vec![enter("remove"), BACK])
        }
        Window::Devices { selected } => {
            let inputs = app.session.inputs();
            let line = |(i, row): (usize, DeviceRow<'_>)| {
                let mut line = match row {
                    DeviceRow::Machine(machine, _) => {
                        switch(inputs.has_machine(machine), &row.label())
                    }
                    DeviceRow::Device(status) => {
                        let dot = match status.state {
                            DeviceState::Failed(_) => " ●  ".red(),
                            DeviceState::Connected => " ●  ".green(),
                            _ => " ○  ".dim(),
                        };
                        Line::from(vec!["    ".into(), dot, row.label().into()])
                    }
                };
                if let Some(note) = row.note() {
                    line.push_span(format!("  {note}").dim());
                }
                (highlight(line, i == *selected), Some(Target::Row(i)))
            };
            let rows = input::rows(&app.devices, &inputs).into_iter().enumerate();
            let mut lines = rows.map(line).collect::<Vec<_>>();
            if lines.is_empty() {
                lines.push(text_line("looking for devices"));
            }
            lines.push(text_line(""));
            lines.push(text_line(
                "Plover HID keyboards are read once they are plugged in.",
            ));
            (
                "Devices",
                lines,
                vec![letter("space", ' ', "on/off"), CLOSE],
            )
        }
        Window::RenameDictionary { dictionary, name } => {
            let (_, extension) = dictionary.name_parts().unwrap_or_default();
            let mut line = input_line("Name", name, true);
            line.push_span(extension.dim());
            let old_name = app.session.short_name(dictionary);
            let lines = vec![
                (line, None),
                text_line(&format!("another name for {old_name}, in every profile")),
            ];
            ("Rename dictionary", lines, vec![enter("rename"), BACK])
        }
        Window::AddDictionary { source: input, at } => {
            let mut lines = vec![
                (input_line("File", input, true), None),
                text_line("Plover JSON, relative to the configuration, or one of these:"),
            ];
            let unused = app.session.unused_dictionaries().into_iter().enumerate();
            lines.extend(unused.map(|(i, name)| {
                let line = Line::from(format!("  {name}"));
                let line = highlight(line, name == input.text);
                (line, Some(Target::Row(i)))
            }));
            let next = Target::Key(KeyCode::Down);
            let hints = vec![("↑↓", "pick", next), enter("add"), BACK];
            let below = app.session.dictionaries().get(*at).filter(|_| *at > 0);
            let title = if let Some(below) = below {
                let below = app.session.short_name(&below.source);
                named = format!("Add dictionary above {below}");
                &named
            } else {
                "Add dictionary"
            };
            (title, lines, hints)
        }
        Window::ConfigDir(input) => {
            let lines = vec![
                (input_line("Folder", input, true), None),
                text_line("its config.toml loads with the default profile"),
            ];
            let hints = vec![enter("load"), ("esc", "cancel", CLOSE.2)];
            ("Configuration folder", lines, hints)
        }
    };
    Content {
        title: title.to_owned(),
        lines,
        hints,
    }
}

/// Draws a window in the middle of an area.
fn draw_window(app: &App, window: &Window, screen: &mut Screen, area: Rect) {
    let Content {
        title,
        lines,
        hints,
    } = window_content(app, window);
    let [area] = Layout::horizontal([Constraint::Max(WINDOW_WIDTH)])
        .flex(Flex::Center)
        .areas(area);
    let mut hints = hint_rows(hints, area.width.saturating_sub(2));
    let problem = words(app.problem.as_deref().unwrap_or_default(), NOTE_WIDTH);
    let height = lines.len() + problem.len() + 3 + hints.len();
    let height = u16::try_from(height).unwrap_or(u16::MAX);
    let [area] = Layout::vertical([Constraint::Max(height)])
        .flex(Flex::Center)
        .areas(area);
    // A list gives up its margins before its rows.
    let margin = u16::from(area.height >= height);
    if margin == 0 {
        hints = vec![hints.concat()];
    }
    let above = hints.len().saturating_sub(1) as u16;
    let block = panel(&title)
        .border_style(Style::new().fg(ACCENT))
        .padding(Padding::new(2, 2, margin, margin + above));
    let inner = block.inner(area);
    screen.frame.render_widget(Clear, area);
    screen.frame.render_widget(block, area);
    screen.targets.push((area, Target::Window));
    // It stays in sight below a list that does not fit.
    let problem_height = u16::try_from(problem.len()).unwrap_or(u16::MAX);
    let [inner, below] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(problem_height)]).areas(inner);
    for (line, row) in problem.into_iter().zip(below.rows()) {
        screen.item((Line::from(line).red(), None), row);
    }

    let selected = app.selected().map(Target::Row);
    let selected = lines
        .iter()
        .position(|l| l.1.is_some() && l.1 == selected)
        .unwrap_or(0);
    let skip = (selected + 1).saturating_sub(inner.height.into());
    let lines = lines.into_iter().skip(skip);
    let is_dictionaries = matches!(window, Window::Dictionaries { .. });
    for ((line, target), row) in lines.zip(inner.rows()) {
        match target {
            Some(target @ Target::Row(i)) if is_dictionaries => {
                draw_dictionary(line, i, target, screen, row);
            }
            _ => screen.item((line, target), row),
        }
    }

    let end = area.right().saturating_sub(1);
    let first = area.bottom().saturating_sub(1 + above);
    for (y, hints) in (first..).zip(hints) {
        let width = hints.iter().map(|h| h.0).sum::<u16>();
        let mut x = end.saturating_sub(width).max(area.x + 1);
        for (width, hint) in hints {
            let width = width.min(end.saturating_sub(x));
            screen.item(hint, Rect::new(x, y, width, 1).intersection(area));
            x += width;
        }
    }
}

/// Splits the hints of a window, with the width of each, into rows of at most a width.
fn hint_rows(hints: Vec<Hint>, max: u16) -> Vec<Vec<(u16, Item)>> {
    let mut rows = vec![Vec::new()];
    let mut used = 0;
    for (key, what, target) in hints {
        let line = Line::from(format!(" {key}: {what} ")).dim();
        let width = line.width() as u16;
        if used > 0 && used + width > max {
            rows.push(Vec::new());
            used = 0;
        }
        used += width;
        if let Some(row) = rows.last_mut() {
            row.push((width, (line, Some(target))));
        }
    }
    rows
}
