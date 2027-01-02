//! The program qlover, which starts one of its frontends.

#[cfg(feature = "gui")]
mod feedback;
mod headless;
#[cfg(feature = "gui")]
mod system;
#[cfg(feature = "self-update")]
mod update;

use qlover::cli::{Args, Command};

/// Starts the frontend that shows when the user names none.
fn run_default(args: &Args) -> anyhow::Result<()> {
    #[cfg(feature = "self-update")]
    return qlover_gui::run(args, Some(update::updater()), Some(feedback::feedback()));
    #[cfg(all(feature = "gui", not(feature = "self-update")))]
    return qlover_gui::run(args, None, Some(feedback::feedback()));
    #[cfg(not(feature = "gui"))]
    return qlover_tui::run(args);
}

fn main() -> anyhow::Result<()> {
    let args = Args::from_env_or_exit();
    args.run_command();
    match args.command {
        Some(Command::Tui) => qlover_tui::run(&args),
        Some(Command::Headless) => headless::run(&args),
        _ => run_default(&args),
    }
}
