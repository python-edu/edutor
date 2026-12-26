//! Native desktop entry point: Windows must not allocate a console.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod clipboard;
mod entry;
mod gui;
mod launch;
mod ui;

fn main() -> std::process::ExitCode {
    entry::run(Some(launch::Frontend::Gui))
}
