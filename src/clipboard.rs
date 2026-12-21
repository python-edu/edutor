//! Optional native text-only clipboard backend, shared by both desktop hosts.
//! Keep the handle alive so a Linux selection remains available to other apps.
use edutor::app::Editor;

#[cfg(feature = "system-clipboard")]
#[derive(Default)]
struct Native {
    handle: Option<arboard::Clipboard>,
}

#[cfg(feature = "system-clipboard")]
impl Native {
    fn handle(&mut self) -> Result<&mut arboard::Clipboard, String> {
        if self.handle.is_none() {
            self.handle = Some(arboard::Clipboard::new().map_err(|error| error.to_string())?);
        }
        Ok(self.handle.as_mut().unwrap())
    }
}

#[cfg(feature = "system-clipboard")]
impl edutor::app::SystemClipboard for Native {
    fn get_text(&mut self) -> Result<String, String> {
        self.handle()?.get_text().map_err(|error| error.to_string())
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        self.handle()?
            .set_text(text)
            .map_err(|error| error.to_string())
    }
}

pub(crate) fn attach(_editor: &mut Editor) {
    #[cfg(feature = "system-clipboard")]
    _editor.set_system_clipboard(Box::new(Native::default()));
}
