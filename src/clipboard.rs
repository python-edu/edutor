//! Optional native text-only clipboard backend, shared by both desktop hosts.
//! Keep the handle alive so a Linux selection remains available to other apps.
use edutor::app::Editor;

#[cfg(feature = "system-clipboard")]
#[derive(Default)]
struct Native {
    handle: Option<arboard::Clipboard>,
    trace: Option<std::path::PathBuf>,
}

#[cfg(feature = "system-clipboard")]
impl Native {
    fn handle(&mut self) -> Result<&mut arboard::Clipboard, String> {
        if self.handle.is_none() {
            self.handle = Some(arboard::Clipboard::new().map_err(|error| error.to_string())?);
        }
        Ok(self.handle.as_mut().unwrap())
    }

    // Opt-in diagnostics only: never record clipboard contents.
    // Avoid terminal output while the TUI owns the screen.
    fn trace(&self, operation: &str, result: Result<usize, &String>) {
        use std::io::Write;
        let Some(path) = &self.trace else { return };
        let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(path) else {
            return;
        };
        let outcome = match result {
            Ok(bytes) => format!("ok bytes={bytes}"),
            Err(error) => format!("error={error}"),
        };
        let _ = writeln!(
            log, "{} pid={} os={} {} {}",
            chrono::Local::now().to_rfc3339(),
            std::process::id(),
            std::env::consts::OS,
            operation,
            outcome,
        );
    }
}

#[cfg(feature = "system-clipboard")]
impl edutor::app::SystemClipboard for Native {
    fn get_text(&mut self) -> Result<String, String> {
        let result = self.handle().and_then(|handle| handle.get_text().map_err(|error| error.to_string()));
        self.trace("get", result.as_ref().map(String::len));
        result
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        let result = self.handle().and_then(|handle| handle.set_text(text).map_err(|error| error.to_string()));
        self.trace("set", result.as_ref().map(|_| text.len()));
        result
    }
}

pub(crate) fn attach(_editor: &mut Editor) {
    #[cfg(feature = "system-clipboard")]
    _editor.set_system_clipboard(Box::new(Native {
        trace: std::env::var_os("EDUTOR_CLIPBOARD_LOG").map(Into::into),
        ..Native::default()
    }));
}
