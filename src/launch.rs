//! CLI parsing and frontend selection, independent of frontend initialization.
use std::{
    ffi::OsString,
    io::{self, IsTerminal},
    path::PathBuf,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frontend {
    Tui,
    Gui,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Invocation {
    Help,
    Version,
    Open {
        requested: Option<Frontend>,
        paths: Vec<PathBuf>,
    },
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Invocation, &'static str> {
    let mut requested = None;
    let mut paths = Vec::new();
    let mut literal = false;
    let mut help = false;
    let mut version = false;
    for arg in args {
        if literal {
            paths.push(PathBuf::from(arg));
            continue;
        }
        let frontend = match arg.to_str() {
            Some("--") => {
                literal = true;
                continue;
            }
            Some("--help" | "-h") => {
                help = true;
                continue;
            }
            Some("--version") => {
                version = true;
                continue;
            }
            Some("--tui") => Frontend::Tui,
            Some("--gui") => Frontend::Gui,
            _ if arg.to_string_lossy().starts_with('-') => return Err("Unknown argument."),
            _ => {
                paths.push(PathBuf::from(arg));
                continue;
            }
        };
        if requested.is_some_and(|previous| previous != frontend) {
            return Err("Conflicting frontend options: --tui and --gui.");
        }
        requested = Some(frontend);
    }

    if help && version || (help || version) && !paths.is_empty() {
        return Err("Help and version cannot be combined with each other or file arguments.");
    }
    Ok(if help {
        Invocation::Help
    } else if version {
        Invocation::Version
    } else {
        Invocation::Open { requested, paths }
    })
}

/// A terminal is preferable even when a graphical session is also present.
/// Partial attachment and SSH indicate terminal intent, not that enough I/O
/// channels exist to run TUI. The terminal host still validates its own I/O.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
    stdin: bool,
    stdout: bool,
    stderr: bool,
    ssh: bool,
}

impl Context {
    pub fn detect() -> Self {
        Self {
            stdin: io::stdin().is_terminal(),
            stdout: io::stdout().is_terminal(),
            stderr: io::stderr().is_terminal(),
            ssh: ["SSH_CONNECTION", "SSH_TTY"]
                .iter()
                .any(|&name| std::env::var_os(name).is_some_and(|value| !value.is_empty())),
        }
    }

    pub fn select(self, requested: Option<Frontend>) -> Frontend {
        requested.unwrap_or(if self.stdin || self.stdout || self.stderr || self.ssh {
            Frontend::Tui
        } else {
            Frontend::Gui
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invocation(args: &[&str]) -> Result<Invocation, &'static str> {
        parse(args.iter().map(|&arg| OsString::from(arg)))
    }

    #[test]
    fn automatic_selection_prefers_terminal_or_ssh_and_otherwise_gui() {
        assert_eq!(Context::default().select(None), Frontend::Gui);
        for context in [
            Context {
                stdin: true,
                stdout: true,
                ..Context::default()
            },
            Context {
                stdin: true,
                ..Context::default()
            },
            Context {
                stdout: true,
                ..Context::default()
            },
            Context {
                stderr: true,
                ..Context::default()
            },
            Context {
                ssh: true,
                ..Context::default()
            },
        ] {
            assert_eq!(context.select(None), Frontend::Tui);
        }
    }

    #[test]
    fn explicit_frontend_overrides_the_detected_context() {
        let terminal = Context {
            stdin: true,
            stdout: true,
            ..Context::default()
        };
        assert_eq!(terminal.select(Some(Frontend::Gui)), Frontend::Gui);
        assert_eq!(
            Context::default().select(Some(Frontend::Tui)),
            Frontend::Tui
        );
    }

    #[test]
    fn parses_empty_window_and_files_in_order() {
        assert_eq!(
            invocation(&[]).unwrap(),
            Invocation::Open {
                requested: None,
                paths: vec![],
            }
        );
        assert_eq!(
            invocation(&["a.txt", "--tui", "b.txt"]).unwrap(),
            Invocation::Open {
                requested: Some(Frontend::Tui),
                paths: vec!["a.txt".into(), "b.txt".into()],
            }
        );
        assert_eq!(
            invocation(&["--gui", "--gui"]).unwrap(),
            Invocation::Open {
                requested: Some(Frontend::Gui),
                paths: vec![],
            }
        );
    }

    #[test]
    fn separator_preserves_literal_filenames_and_order() {
        assert_eq!(
            invocation(&["--tui", "--", "--gui", "-h", "--"]).unwrap(),
            Invocation::Open {
                requested: Some(Frontend::Tui),
                paths: vec!["--gui".into(), "-h".into(), "--".into()],
            }
        );
    }

    #[test]
    fn informational_invocations_need_no_frontend() {
        assert_eq!(invocation(&["--help"]).unwrap(), Invocation::Help);
        assert_eq!(invocation(&["--gui", "-h"]).unwrap(), Invocation::Help);
        assert_eq!(
            invocation(&["--tui", "--version"]).unwrap(),
            Invocation::Version
        );
    }

    #[test]
    fn rejects_conflicts_unknown_options_and_mixed_information_requests() {
        for args in [
            &["--gui", "--tui"][..],
            &["--tui", "--gui", "--help"],
            &["--unknown"],
            &["--help", "--version"],
            &["--version", "a.txt"],
        ] {
            assert!(invocation(args).is_err(), "{args:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_paths_are_not_lossily_converted() {
        use std::os::unix::ffi::OsStringExt;
        let name = OsString::from_vec(vec![b'a', 0xff]);
        assert_eq!(
            parse([name.clone()]).unwrap(),
            Invocation::Open {
                requested: None,
                paths: vec![PathBuf::from(name)],
            }
        );
    }
}
