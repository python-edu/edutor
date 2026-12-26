#[cfg(feature = "gui")]
use crate::gui;
use crate::{
    launch::{self, Context, Frontend, Invocation},
    ui,
};
use std::process::ExitCode;

pub fn run(default_frontend: Option<Frontend>) -> ExitCode {
    let (requested, paths) = match launch::parse(std::env::args_os().skip(1)) {
        Ok(Invocation::Version) => {
            println!("Edutor {}", edutor::VERSION);
            return ExitCode::SUCCESS;
        }
        Ok(Invocation::Help) => {
            println!("Usage: edutor [--tui | --gui] [--] [FILE ...]");
            println!("       edutor --version | --help");
            println!(
                "Open one or more files, or an empty window. F1 Help, F4 profile, default Palette: Ctrl+: (Classic), : (modal)."
            );
            println!("  --tui  Use the terminal frontend (requires interactive input and output).");
            #[cfg(feature = "gui")]
            println!("  --gui  Use the graphical frontend.");
            #[cfg(not(feature = "gui"))]
            println!("  --gui  Use the graphical frontend (requires a build with --features gui).");
            println!("  --     Treat all remaining arguments as filenames.");
            return ExitCode::SUCCESS;
        }
        Ok(Invocation::Open { requested, paths }) => (requested, paths),
        Err(error) => {
            eprintln!("{error} Run edutor --help.");
            return ExitCode::FAILURE;
        }
    };
    let result = match Context::detect().select(requested.or(default_frontend)) {
        Frontend::Tui => ui::run(paths),
        #[cfg(feature = "gui")]
        Frontend::Gui => gui::run(paths),
        #[cfg(not(feature = "gui"))]
        Frontend::Gui => {
            Err("Graphical frontend is not enabled. Build with --features gui or use --tui.".into())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Edutor: {error}");
            ExitCode::FAILURE
        }
    }
}
