mod clipboard;
mod entry;
#[cfg(feature = "gui")]
mod gui;
mod launch;
mod ui;

fn main() -> std::process::ExitCode {
    entry::run(None)
}
