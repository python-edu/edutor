//! Shared bounded configuration file lifecycle. Only validated snapshots reach the editor.
use crate::interaction::{keymap::Keymap, settings::{Snapshot as Settings, Change}};
use std::marker::PhantomData;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

const LIMIT: u64 = 256 * 1024;
type Snapshot = Result<Option<String>, String>;

fn path(filename: &str) -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| super::paths::home().map(|p| p.join(".config")))
    }?;
    Some(base.join("edutor").join(filename))
}

fn read(path: &PathBuf) -> Snapshot {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut buffer = String::new();
    file.take(LIMIT + 1)
        .read_to_string(&mut buffer)
        .map_err(|e| e.to_string())?;
    if buffer.len() as u64 > LIMIT {
        return Err("File exceeds 256 KiB".into());
    }
    Ok(Some(buffer))
}

fn create_template(path: &PathBuf, template: &str) -> Result<(), String> {
    fs::create_dir_all(path.parent().expect("config directory")).map_err(|e| e.to_string())?;
    match OpenOptions::new().create_new(true).write(true).open(path) {
        Ok(mut file) => file
            .write_all(template.as_bytes())
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) trait Config: Default {
    const FILE: &'static str;
    fn parse(source: &str) -> Result<Self, String> where Self: Sized;
    fn template() -> String;
}
impl Config for Keymap {
    const FILE: &'static str = "keymaps.toml";
    fn parse(source: &str) -> Result<Self, String> { Keymap::parse(source) }
    fn template() -> String { Keymap::template() }
}
impl Config for Settings {
    const FILE: &'static str = "config.toml";
    fn parse(source: &str) -> Result<Self, String> { Settings::parse(source) }
    fn template() -> String { Settings::template() }
}

pub(super) struct ConfigFile<T: Config> {
    path: Option<PathBuf>,
    seen: Option<Snapshot>,
    next: Instant,
    worker: Option<Receiver<Snapshot>>,
    config: PhantomData<T>,
}
impl<T: Config> ConfigFile<T> {
    pub fn new() -> Self {
        Self {
            path: path(T::FILE),
            seen: None,
            next: Instant::now(),
            worker: None,
            config: PhantomData,
        }
    }

    #[cfg(test)]
    pub(super) fn disabled() -> Self {
        Self {
            path: None,
            seen: None,
            next: Instant::now(),
            worker: None,
            config: PhantomData,
        }
    }

    fn accept(&mut self, snapshot: Snapshot) -> Option<Result<T, String>> {
        if self.seen.as_ref() == Some(&snapshot) {
            return None;
        }
        self.seen = Some(snapshot.clone());
        Some(
            match snapshot {
                Ok(Some(text)) => T::parse(&text),
                Ok(None) => Ok(T::default()),
                Err(e) => Err(e),
            }
            .map_err(|e| format!("{}: {}", if T::FILE == "keymaps.toml" { "Keymaps" } else { "Config" }, e.lines().collect::<Vec<_>>().join(" "))),
        )
    }

    pub fn initial(&mut self) -> Option<Result<T, String>> {
        let path = self.path.as_ref()?;
        let initial = match read(path) {
            Ok(None) => create_template(path, &T::template()).and_then(|_| read(path)),
            other => other,
        };
        self.accept(initial)
    }

    pub fn tick(&mut self) -> Option<Result<T, String>> {
        if let Some(worker) = &self.worker {
            let snapshot = match worker.try_recv() {
                Ok(snapshot) => snapshot,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Err("Configuration reader stopped".into()),
            };
            self.worker = None;
            self.next = Instant::now() + Duration::from_millis(500);
            return self.accept(snapshot);
        }
        let path = self.path.as_ref()?;
        if Instant::now() >= self.next {
            let path = path.clone();
            let (send, receive) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = send.send(read(&path));
            });
            self.worker = Some(receive);
        }
        None
    }
}

/// Edit only one known assignment, preserving other options and user comments.
/// Standard commented examples are activated in place whenever possible.
fn updated_settings(source: &str, change: Change) -> Result<(String, Settings), String> {
    let mut desired = Settings::parse(source)?;
    desired.apply(change);
    let setting = change.setting();
    let (group, key) = setting.field();
    let literal = setting.toml_literal(desired);
    let comment = format!("# {key} = {}", setting.toml_literal(Settings::default()));
    let mut candidate = String::new();
    let mut activated = false;
    for line in source.split_inclusive('\n') {
        if !activated && line.trim_end_matches(['\r', '\n']) == comment {
            candidate.push_str(&format!("{key} = {literal}"));
            candidate.push_str(&line[comment.len()..]);
            activated = true;
        } else {
            candidate.push_str(line);
        }
    }
    if activated && Settings::parse(&candidate).ok() == Some(desired) {
        return Ok((candidate, desired));
    }
    let mut doc = source.parse::<toml_edit::DocumentMut>().map_err(|e| e.to_string())?;
    if !doc.as_table().contains_key(group) {
        doc.as_table_mut().insert(group, toml_edit::Item::Table(toml_edit::Table::new()));
    }
    let table = doc.as_table_mut().get_mut(group)
        .and_then(toml_edit::Item::as_table_like_mut).ok_or("Expected settings table")?;
    let mut value = literal.parse::<toml_edit::Value>().map_err(|e| e.to_string())?;
    if let Some(old) = table.get_mut(key) {
        let old = old.as_value_mut().ok_or("Expected settings value")?;
        *value.decor_mut() = old.decor().clone();
        *old = value;
    } else {
        table.insert(key, toml_edit::Item::Value(value));
    }
    let output = doc.to_string();
    if Settings::parse(&output)? != desired {
        return Err("Configuration edit changed other settings; file left intact".into());
    }
    Ok((output, desired))
}

impl ConfigFile<Settings> {
    /// A successful write acknowledges exactly the bytes published. If another
    /// program changed the file since the last read, return the merged snapshot
    /// for the editor to apply, otherwise preserve other temporary runtime state.
    pub fn persist(&mut self, change: Change) -> Result<Option<Settings>, String> {
        use super::file_io::{Target, Temp};
        use crate::text::SourceStamp;
        use std::sync::Arc;
        let Some(path) = self.path.clone() else { return Ok(None); };
        let parent = path.parent().ok_or("Configuration directory missing")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let target = match fs::symlink_metadata(&path) {
            Ok(_) => Target::Existing(Arc::new(SourceStamp::capture(&path).map_err(|e| e.to_string())?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Target::New(path.clone()),
            Err(e) => return Err(e.to_string()),
        };
        let permissions = target.verify()?;
        let before = read(&path)?;
        let external_change = self.seen.as_ref() != Some(&Ok(before.clone()));
        let source = before.clone().unwrap_or_else(Settings::template);
        let (output, settings) = updated_settings(&source, change)?;
        if output.len() as u64 > LIMIT { return Err("Configuration exceeds 256 KiB".into()); }
        if before.as_deref() != Some(output.as_str()) {
            let temp = Temp::new(parent).map_err(|e| e.to_string())?;
            let data = temp.data();
            let mut options = OpenOptions::new();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&data).map_err(|e| e.to_string())?;
            file.write_all(output.as_bytes()).map_err(|e| e.to_string())?;
            if let Some(permissions) = permissions {
                file.set_permissions(permissions).map_err(|e| e.to_string())?;
            }
            file.sync_all().map_err(|e| e.to_string())?;
            drop(file);
            target.verify()?;
            if read(&path)? != before {
                return Err("Configuration changed on disk; retry set".into());
            }
            match target {
                Target::New(_) => fs::hard_link(&data, &path),
                Target::Existing(_) => fs::rename(&data, &path),
            }.map_err(|e| e.to_string())?;
            #[cfg(unix)]
            if let Ok(dir) = fs::File::open(parent) { let _ = dir.sync_all(); }
        }
        // Discard any outstanding read of the previous revision.
        self.worker = None;
        self.seen = Some(Ok(Some(output)));
        self.next = Instant::now() + Duration::from_millis(500);
        Ok(external_change.then_some(settings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_edit_activates_template_and_preserves_existing_comments() {
        use crate::interaction::settings::{Numbers, WrapPolicy};
        let template = Settings::template();
        let (source, settings) = updated_settings(&template, Change::WrapWidth(83)).unwrap();
        assert_eq!(settings.wrap_width, 83);
        assert_eq!(source, template.replace("# wrap_width = 0", "wrap_width = 83"));
        let custom = "# personal\n[editor]\nnumbers = 'relative' # my note\nwrap_width = 79 # width\n";
        let (edited, snapshot) = updated_settings(custom, Change::Numbers(Numbers::Off)).unwrap();
        assert!(edited.contains("# personal") && edited.contains("# my note") && edited.contains("# width"));
        assert_eq!(snapshot.numbers, Numbers::Off);
        assert_eq!(snapshot.wrap_width, 79);
        let (edited, snapshot) = updated_settings(&edited, Change::Wrap(WrapPolicy::Word)).unwrap();
        assert_eq!(Settings::parse(&edited).unwrap(), snapshot);
        assert_eq!(snapshot.wrap, WrapPolicy::Word);
        assert_eq!(snapshot.wrap_width, 79);
        let (edited, snapshot) = updated_settings("editor = { numbers = 'off' } # inline\n", Change::WrapWidth(101)).unwrap();
        assert!(edited.contains("# inline"));
        assert_eq!(snapshot.wrap_width, 101);
        assert_eq!(snapshot.numbers, Numbers::Off);
        assert!(updated_settings("[editor]\nnumbers = 99", Change::WrapWidth(83)).is_err());
    }

    #[test]
    fn persistence_merges_external_changes_and_can_restart_from_missing_file() {
        use crate::interaction::settings::{Numbers, WrapPolicy};
        let path = std::env::temp_dir().join(format!("edutor-persist-{}-{:?}/config.toml",
            std::process::id(), std::thread::current().id()));
        let mut file = ConfigFile::<Settings>::disabled();
        file.path = Some(path.clone());
        let _ = fs::remove_dir_all(path.parent().unwrap());
        assert_eq!(file.persist(Change::WrapWidth(83)).unwrap().unwrap().wrap_width, 83);
        let mut restarted = ConfigFile::<Settings>::disabled();
        restarted.path = Some(path.clone());
        assert_eq!(restarted.initial().unwrap().unwrap().wrap_width, 83);
        fs::write(&path, "# externally edited\n[editor]\nnumbers = \"off\"\n").unwrap();
        let merged = restarted.persist(Change::Wrap(WrapPolicy::Word)).unwrap().unwrap();
        assert_eq!(merged.numbers, Numbers::Off);
        assert_eq!(merged.wrap, WrapPolicy::Word);
        assert!(fs::read_to_string(&path).unwrap().contains("# externally edited"));
        assert!(restarted.initial().is_none());
        let invalid = "[editor]\nwrap_width = -1";
        fs::write(&path, invalid).unwrap();
        assert!(restarted.persist(Change::WrapWidth(80)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn config_reader_creates_template_and_does_not_replace_user_text() {
        let path = std::env::temp_dir().join(format!("edutor-config-{}-{:?}/config.toml",
            std::process::id(), std::thread::current().id()));
        let mut file = ConfigFile::<Settings>::disabled();
        file.path = Some(path.clone());
        assert_eq!(file.initial().unwrap().unwrap(), Settings::default());
        assert_eq!(fs::read_to_string(&path).unwrap(), Settings::template());
        let text = "# User comment\n[editor]\nnumbers = \"off\"\n";
        fs::write(&path, text).unwrap();
        assert_eq!(file.initial().unwrap().unwrap().numbers, crate::interaction::settings::Numbers::Off);
        assert!(file.initial().is_none());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        fs::write(&path, "[editor]\nnumbers = 7").unwrap();
        assert!(file.initial().unwrap().is_err());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
