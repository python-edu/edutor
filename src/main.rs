mod ui;

use std::{path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let path = match args.as_slice() {
        [] => None,
        [argument] if argument == "--version" => {
            println!("Edutor {}", edutor::VERSION);
            return ExitCode::SUCCESS;
        }
        [argument] if argument == "--help" || argument == "-h" => {
            println!("Usage: edutor [FILE | --version | --help]");
            println!("Open a file or start a new document. F1 Help, Ctrl+Q Quit.");
            println!("Preview: Ctrl+S saves, Ctrl+Shift+S (or temporary F2) saves as.");
            return ExitCode::SUCCESS;
        }
        [argument] if !argument.to_string_lossy().starts_with('-') => Some(PathBuf::from(argument)),
        [separator, argument] if separator == "--" => Some(PathBuf::from(argument)),
        _ => {
            eprintln!("Unknown arguments. Run edutor --help.");
            return ExitCode::FAILURE;
        }
    };
    match ui::run(path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Edutor: {error}");
            ExitCode::FAILURE
        }
    }
}
