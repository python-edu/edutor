mod ui;

use std::{path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let paths = match args.as_slice() {
        [argument] if argument == "--version" => {
            println!("Edutor {}", edutor::VERSION);
            return ExitCode::SUCCESS;
        }
        [argument] if argument == "--help" || argument == "-h" => {
            println!("Usage: edutor [FILE ... | --version | --help]");
            println!(
                "Open one or more files, or a new document. F1 Help, F4 profile, default Palette: Ctrl+: (Classic), : (modal)."
            );
            return ExitCode::SUCCESS;
        }
        [separator, rest @ ..] if separator == "--" => rest.iter().map(PathBuf::from).collect(),
        args if args
            .iter()
            .all(|arg| !arg.to_string_lossy().starts_with('-')) =>
        {
            args.iter().map(PathBuf::from).collect()
        }
        _ => {
            eprintln!("Unknown arguments. Run edutor --help.");
            return ExitCode::FAILURE;
        }
    };
    match ui::run(paths) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Edutor: {error}");
            ExitCode::FAILURE
        }
    }
}
