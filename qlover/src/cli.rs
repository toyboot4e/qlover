//! Command line of qlover, which all frontends share.

#[cfg(not(target_family = "wasm"))]
pub mod environment;
#[cfg(test)]
mod test;

use std::{
    ffi::OsString,
    fmt,
    path::{Path, PathBuf},
    process,
    sync::Arc,
};

use crate::config::{self, Config, ConfigError, plugin::PluginCommand};

/// Subcommand of qlover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Runs in the terminal, even if there is a GUI.
    Tui,
    /// Runs without a window, printing strokes and messages.
    Headless,
    /// Checks the configuration and prints a [`Report`] instead of running, after the
    /// [`Environment`](environment::Environment) that it is for.
    Doctor,
    /// Prints the directory of the configuration.
    ConfigDir,
    /// Prints the configuration file, which may not exist.
    ConfigFile,
    /// Sends a command to the qlover that runs with the configuration.
    SendCommand(String),
    /// Installs or updates plugins.
    Plugin(PluginCommand),
    /// Writes the profile as a [table](crate::table) for a keyboard.
    Export(PathBuf),
    /// Prints [`Args::VERSION`].
    Version,
}

/// Where [`Args`] read the configuration from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigLocation {
    /// Configuration file, which must exist.
    File(PathBuf),
    /// Directory of a [`CONFIG_FILE`](config::CONFIG_FILE), as in [`Config::load_dir`].
    Dir(PathBuf),
}

/// Command line of qlover, with the options that pick the configuration.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Subcommand, if any.
    pub command: Option<Command>,
    /// Configuration, instead of [`Config::default_path`].
    pub config: Option<ConfigLocation>,
    /// Profile to use, instead of the default one of the configuration.
    pub profile: Option<String>,
    /// Whether [`Command::Export`] leaves out the word list of the orthography.
    pub no_word_list: bool,
}

impl Args {
    /// Name of the command with its version.
    pub const VERSION: &str = concat!("qlover ", env!("CARGO_PKG_VERSION"));

    /// Name of the application with its version, as the frontends show it.
    pub const TITLE: &str = concat!("Qlover ", env!("CARGO_PKG_VERSION"));

    /// Help text of the commands and options.
    pub const USAGE: &str = "\
Commands:
  tui                 Run in the terminal
  headless            Run without a window, printing strokes and messages
  doctor              Check the configuration and its dictionaries, and print what a
                      bug report needs, then exit
  config-dir          Print the directory of the configuration, then exit
  config-file         Print the path of the configuration file, then exit
  send-command <CMD>  Have the running Qlover do {PLOVER:<CMD>}, such as lookup
  export <FILE>       Write the system and dictionaries for the firmware of a keyboard
  plugin install <URL>    Clone a plugin and fetch its sources, with git
  plugin reinstall <URL>  Install a plugin in place of the one there, with its changes lost;
                          the name of an installed one works too
  plugin update [<NAME>]  Pull the installed plugins, or one, and fetch their sources
  plugin uninstall <NAME> Remove an installed plugin, with its changes lost
  plugin fetch <PLUGIN> [<SOURCE>...]
                          Fetch the sources of a plugin, given its name or folder, or only
                          those named, as optional ones have to be
  plugin unfetch <PLUGIN> <SOURCE>
                          Remove an optional source of a plugin

Options:
  --config <FILE>     Configuration file, instead of <config dir>/qlover/config.toml
  --config-dir <DIR>  Directory of config.toml, instead of <config dir>/qlover
  --profile <NAME>    Profile to use, instead of the default one
  --no-word-list      Leave the word list out of an export, which takes 4 bytes for each word
  -h, --help          Print this help
  -V, --version       Print the version

A folder qlover-data next to the program keeps the configuration and the plugins
instead of the folders of the user.";

    /// Reads the configuration that the options pick.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::load`] and [`Config::load_dir`] do.
    pub fn load_config(&self) -> Result<Config, ConfigError> {
        match &self.config {
            None => Config::load(None),
            Some(ConfigLocation::File(path)) => Config::load(Some(path)),
            Some(ConfigLocation::Dir(dir)) => Config::load_dir(dir),
        }
    }

    /// Reads the configuration that the options pick, to start with.
    ///
    /// A file that is not TOML reads as an empty one, with its error among the
    /// [problems](Config::take_problems), and is not written to until it is fixed.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read.
    pub fn start_config(&self) -> Result<Config, ConfigError> {
        self.load_config().or_else(|e| match e {
            ConfigError::Parse { ref path, .. } => Ok(Config::empty(path.clone(), e)),
            e => Err(e),
        })
    }

    /// Returns the configuration file that the options pick, if the platform has a configuration
    /// directory or one was given.
    pub fn config_path(&self) -> Option<PathBuf> {
        match &self.config {
            None => Config::default_path(),
            Some(ConfigLocation::File(path)) => Some(path.clone()),
            Some(ConfigLocation::Dir(dir)) => Some(config::file_in(dir)),
        }
    }

    /// Parses command-line arguments, without the program name.
    ///
    /// Returns `None` if the arguments ask for help.
    ///
    /// # Errors
    ///
    /// Returns a [`lexopt::Error`] for an unknown or incomplete option, or for more than one of
    /// `--config` and `--config-dir`.
    pub fn parse(
        args: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Result<Option<Self>, lexopt::Error> {
        use lexopt::prelude::*;

        let mut parsed = Self::default();
        let mut parser = lexopt::Parser::from_args(args);
        while let Some(arg) = parser.next()? {
            match arg {
                Long(flag @ ("config" | "config-dir")) => {
                    if parsed.config.is_some() {
                        return Err("only one of --config and --config-dir may be given".into());
                    }
                    let is_file = flag == "config";
                    let path = PathBuf::from(parser.value()?);
                    parsed.config = Some(if is_file {
                        ConfigLocation::File(path)
                    } else {
                        ConfigLocation::Dir(path)
                    });
                }
                Long("profile") => parsed.profile = Some(parser.value()?.string()?),
                Short('h') | Long("help") => return Ok(None),
                Short('V') | Long("version") => {
                    parsed.command = Some(Command::Version);
                    return Ok(Some(parsed));
                }
                Value(value) if parsed.command.is_none() && value == "tui" => {
                    parsed.command = Some(Command::Tui);
                }
                Value(value) if parsed.command.is_none() && value == "headless" => {
                    parsed.command = Some(Command::Headless);
                }
                Value(value) if parsed.command.is_none() && value == "doctor" => {
                    parsed.command = Some(Command::Doctor);
                }
                Value(value) if parsed.command.is_none() && value == "config-dir" => {
                    parsed.command = Some(Command::ConfigDir);
                }
                Value(value) if parsed.command.is_none() && value == "config-file" => {
                    parsed.command = Some(Command::ConfigFile);
                }
                Value(value) if parsed.command.is_none() && value == "send-command" => {
                    let command = parser.value()?.string()?;
                    parsed.command = Some(Command::SendCommand(command));
                }
                Value(value) if parsed.command.is_none() && value == "export" => {
                    parsed.command = Some(Command::Export(parser.value()?.into()));
                }
                Long("no-word-list") => {
                    parsed.no_word_list = true;
                }
                Value(value) if parsed.command.is_none() && value == "plugin" => {
                    let command = match parser.value()?.string()?.as_str() {
                        "install" => PluginCommand::Install(parser.value()?.string()?),
                        "reinstall" => PluginCommand::Reinstall(parser.value()?.string()?),
                        "update" => PluginCommand::Update(None),
                        "uninstall" => PluginCommand::Uninstall(parser.value()?.string()?),
                        "fetch" => PluginCommand::Fetch {
                            plugin: parser.value()?.into(),
                            sources: Vec::new(),
                        },
                        "unfetch" => PluginCommand::Unfetch {
                            plugin: parser.value()?.into(),
                            source: parser.value()?.string()?,
                        },
                        other => return Err(format!("unknown plugin command {other:?}").into()),
                    };
                    parsed.command = Some(Command::Plugin(command));
                }
                Value(value)
                    if parsed.command == Some(Command::Plugin(PluginCommand::Update(None))) =>
                {
                    let command = PluginCommand::Update(Some(value.string()?));
                    parsed.command = Some(Command::Plugin(command));
                }
                Value(value) => match &mut parsed.command {
                    Some(Command::Plugin(PluginCommand::Fetch { sources, .. })) => {
                        sources.push(value.string()?);
                    }
                    _ => return Err(Value(value).unexpected()),
                },
                _ => return Err(arg.unexpected()),
            }
        }
        Ok(Some(parsed))
    }

    /// Runs the subcommand and exits, unless there is none or it names a frontend.
    #[cfg(not(target_family = "wasm"))]
    pub fn run_command(&self) {
        match &self.command {
            None | Some(Command::Tui | Command::Headless) => {}
            Some(Command::Doctor) => {
                let report = Report::new(self);
                let environment = environment::Environment::new(self);
                let text = format!("- Version: {}\n{environment}{report}", Self::VERSION);
                let home = dirs::home_dir();
                let hidden = home.map(|home| environment::hide_home(&text, &home));
                print!("{}", hidden.unwrap_or(text));
                process::exit(if report.is_ok() { 0 } else { 1 });
            }
            Some(Command::Version) => {
                println!("{}", Self::VERSION);
                process::exit(0);
            }
            Some(Command::ConfigDir) => exit_with(self.print_config_path(config::dir_of)),
            Some(Command::ConfigFile) => exit_with(self.print_config_path(|path| path)),
            Some(Command::Plugin(command)) => exit_with(command.run()),
            Some(Command::Export(path)) => exit_with(self.export(path)),
            Some(Command::SendCommand(command)) => {
                let path = self.config_path().unwrap_or_default();
                let dir = config::dir_of(&path);
                if let Err(e) = crate::remote::send(dir, command) {
                    eprintln!("error: no running Qlover found for {}: {e}", dir.display());
                    process::exit(1);
                }
                process::exit(0);
            }
        }
    }

    /// Prints what a function takes from the absolute path of the configuration file.
    #[cfg(not(target_family = "wasm"))]
    fn print_config_path(
        &self,
        of: impl Fn(&Path) -> &Path,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = self.config_path().ok_or(ConfigError::NoConfigDir)?;
        println!("{}", of(&std::path::absolute(path)?).display());
        Ok(())
    }

    /// Writes the profile that the options pick as a [table](crate::table), and prints its size.
    ///
    /// # Errors
    ///
    /// Returns an error if the profile cannot be loaded whole, keyboards lack something that it
    /// needs, or the file cannot be written.
    #[cfg(not(target_family = "wasm"))]
    pub fn export(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let mut setup = config::Setup::load(self.load_config()?, self.profile.as_deref())?;
        if let Some(problem) = setup.config.take_problems().into_iter().next() {
            return Err(problem.into());
        }
        let table = crate::table::write(&setup, !self.no_word_list)?;
        std::fs::write(path, &table)?;
        println!("{}: {} bytes", path.display(), table.len());
        Ok(())
    }

    /// Parses the arguments of the process, printing the help and exiting if they ask for it or
    /// are invalid.
    pub fn from_env_or_exit() -> Self {
        match Self::parse(std::env::args_os().skip(1)) {
            Ok(Some(args)) => args,
            Ok(None) => {
                println!("{}\n\n{}", Self::VERSION, Self::USAGE);
                process::exit(0);
            }
            Err(e) => {
                eprintln!("error: {e}\n\n{}", Self::USAGE);
                process::exit(2);
            }
        }
    }
}

/// Outcome of checking the configuration that [`Args`] pick, as `doctor` prints it.
#[derive(Debug)]
pub struct Report {
    /// Configuration file, if the platform has a configuration directory or one was given.
    pub path: Option<PathBuf>,
    /// Whether the file exists.
    ///
    /// A missing file at the default path reads as an empty one.
    pub exists: bool,
    /// Problems found, from [`Config::load`] and [`Config::check`].
    pub problems: Vec<Arc<ConfigError>>,
}

impl Report {
    /// Loads and checks the configuration that [`Args`] pick.
    pub fn new(args: &Args) -> Self {
        let (path, problems) = match args.load_config() {
            Ok(mut config) => {
                let mut problems = config.take_problems();
                let found = config.check(args.profile.as_deref());
                problems.extend(found.into_iter().map(Arc::new));
                (Some(config.path().to_owned()), problems)
            }
            Err(e) => (args.config_path(), vec![Arc::new(e)]),
        };
        let exists = path.as_deref().is_some_and(Path::exists);
        Self {
            path,
            exists,
            problems,
        }
    }

    /// Returns whether no problem was found.
    pub fn is_ok(&self) -> bool {
        self.problems.is_empty()
    }
}

/// Writes Markdown, so that it reads well in an issue.
impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.path {
            Some(path) if self.exists => writeln!(f, "- Config: `{}`", path.display())?,
            Some(path) => {
                let path = path.display();
                writeln!(f, "- Config: `{path}` (not found, using defaults)")?;
            }
            None => writeln!(f, "- Config: none")?,
        }
        match self.problems.len() {
            0 => return writeln!(f, "\nNo problems found."),
            1 => writeln!(f, "\n1 problem found:")?,
            n => writeln!(f, "\n{n} problems found:")?,
        }
        writeln!(f, "\n```text")?;
        for problem in &self.problems {
            writeln!(f, "error: {problem}")?;
            let mut source = std::error::Error::source(&**problem);
            while let Some(e) = source {
                writeln!(f, "  caused by: {e}")?;
                source = e.source();
            }
        }
        writeln!(f, "```")
    }
}

/// Exits after a subcommand, printing its error and the causes of that, if any.
#[cfg(not(target_family = "wasm"))]
fn exit_with<E: Into<Box<dyn std::error::Error>>>(result: Result<(), E>) -> ! {
    let Err(e) = result.map_err(Into::into) else {
        process::exit(0);
    };
    eprintln!("error: {e}");
    let mut source = e.source();
    while let Some(e) = source {
        eprintln!("  caused by: {e}");
        source = e.source();
    }
    process::exit(1);
}
