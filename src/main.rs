use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);

    match (args.next(), args.next()) {
        (None, None) => {
            println!(
                "Edutor {} — progressive opening development",
                edutor::VERSION
            );
            ExitCode::SUCCESS
        }
        (Some(argument), None) if argument == "--version" => {
            println!("Edutor {}", edutor::VERSION);
            ExitCode::SUCCESS
        }
        (Some(argument), None) if argument == "--help" => {
            println!("Usage: edutor [--version | --help]");
            println!(
                "The core supports progressive opening and early editing; the editor interface is not implemented yet."
            );
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("Unknown arguments. Run edutor --help.");
            ExitCode::FAILURE
        }
    }
}
