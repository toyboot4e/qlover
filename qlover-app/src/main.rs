//! The program qlover, which starts one of its frontends.

mod headless;

use qlover::config::{Args, Command};

/// Starts the frontend that shows when the user names none.
fn run_default(args: &Args) -> anyhow::Result<()> {
    #[cfg(feature = "gui")]
    return qlover_gui::run(args);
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
