//! Shared bounded configuration file lifecycle. Only validated snapshots reach the editor.
use crate::interaction::{keymap::Keymap, settings::{Snapshot as Settings, Change, Setting}};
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
        let initial = if T::FILE == "config.toml" && matches!(&initial, Ok(Some(text)) if Settings::parse(text).is_ok()) {
            // A read-only filesystem must not prevent using valid overrides.
            match edit_config(path, annotate_settings) {
                Ok(text) => Ok(Some(text)),
                Err(_) => initial,
            }
        } else { initial };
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

/// Refresh generated comments in the ordinary section-based configuration.
/// Preserve active assignments verbatim, including their inline comments.
fn annotate_settings(source: &str) -> Result<String, String> {
    let settings = Settings::parse(source)?;
    let table: toml::Table = source.parse::<toml::Table>().map_err(|e| e.to_string())?;
    let newline = if source.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = source.split_inclusive('\n').map(str::to_owned).collect();
    for setting in Setting::ALL {
        let (group, key) = setting.field();
        let header = format!("[{group}]");
        let is_header = |line: &String| line.trim().split('#').next().unwrap_or("").trim() == header;
        let start = match lines.iter().position(is_header) {
            Some(i) => i + 1,
            None if !table.contains_key(group) => {
                if let Some(last) = lines.last_mut() {
                    if !last.ends_with('\n') { last.push_str(newline); }
                }
                lines.push(format!("{newline}{header}{newline}"));
                lines.len()
            }
            // Inline and dotted tables are deliberately not reformatted.
            None => continue,
        };
        let end = (start..lines.len()).find(|&i| lines[i].trim_start().starts_with('[')).unwrap_or(lines.len());
        let active = table.get(group).and_then(toml::Value::as_table).is_some_and(|t| t.contains_key(key));
        let assignment = (start..end).find(|&i| {
            let line = lines[i].trim();
            let line = if active { line } else { line.strip_prefix("# ").unwrap_or("") };
            if active {
                line.split_once('=').is_some_and(|(name, _)| name.trim() == key)
            } else {
                line == format!("{key} = {}", setting.toml_literal(Settings::default()))
                    || (setting == Setting::Wrap && line == "wrap = \"off\""
                        && i >= start + 3 && lines[i-3].trim() == "# Visual line wrapping"
                        && lines[i-2].starts_with("# Values: ") && lines[i-1].starts_with("# Default: "))
            }
        });
        let annotation = setting.annotation().replace('\n', newline);
        let example = format!("# {key} = {}{newline}", setting.toml_literal(Settings::default()));
        if let Some(i) = assignment {
            // Recognize only our generated three-line annotation, including
            // the two previous wrap descriptions. Other comments are untouched.
            let generated = i >= start + 3 && {
                let description = lines[i-3].trim();
                (description == format!("# {}", setting.description())
                    || (setting == Setting::Wrap && description == "# Visual line wrapping")
                    || (setting == Setting::WrapWidth && description == "# Maximum wrap columns (0 = window)"))
                    && lines[i-2].starts_with("# Values: ")
                    && lines[i-1].starts_with("# Default: ")
            };
            let first = if generated { i - 3 } else { i };
            let mut replacement: Vec<String> = annotation.split_inclusive('\n').map(str::to_owned).collect();
            replacement.push(if active { lines[i].clone() } else { example });
            let mut first = first;
            while first > start && lines[first-1].trim().is_empty() {
                first -= 1;
            }
            replacement.insert(0, newline.to_owned());
            lines.splice(first..=i, replacement);
        } else if !active {
            if end > 0 && !lines[end-1].ends_with('\n') { lines[end-1].push_str(newline); }
            let separator = if end > 0 && !lines[end-1].trim().is_empty() { newline } else { "" };
            let block = format!("{separator}{annotation}{example}{newline}");
            lines.splice(end..end, block.split_inclusive('\n').map(str::to_owned));
        }
    }
    for i in (1..lines.len()).rev() {
        let header = lines[i].trim().split('#').next().unwrap_or("").trim();
        if matches!(header, "[editor]" | "[hints]") && !lines[i-1].trim().is_empty() {
            lines.insert(i, newline.to_owned());
        }
    }
    let output = lines.concat();
    // Reject even an equivalent effective setting if the active TOML data changed.
    let mut after: toml::Table = output.parse::<toml::Table>().map_err(|e| e.to_string())?;
    for group in ["editor", "hints"] {
        if !table.contains_key(group) && after.get(group).and_then(toml::Value::as_table).is_some_and(|t| t.is_empty()) {
            after.remove(group);
        }
    }
    if after != table || Settings::parse(&output)? != settings {
        return Err("Generated comments would change configuration; file left intact".into());
    }
    Ok(output)
}

/// Restore the embedded default by removing only this explicit override.
fn reset_setting(source: &str, setting: Setting, desired: Settings) -> Result<String, String> {
    let (group, key) = setting.field();
    let mut expected = source.parse::<toml::Table>().map_err(|e| e.to_string())?;
    let Some(entries) = expected.get_mut(group).and_then(toml::Value::as_table_mut) else {
        return Ok(source.to_owned());
    };
    if entries.remove(key).is_none() {
        return Ok(source.to_owned());
    }
    // A removed final dotted assignment can also remove its empty table.
    if entries.is_empty() { expected.remove(group); }
    let valid = |output: &str| {
        let Ok(mut actual) = output.parse::<toml::Table>() else { return false; };
        if actual.get(group).and_then(toml::Value::as_table).is_some_and(|t| t.is_empty()) {
            actual.remove(group);
        }
        actual == expected && Settings::parse(output).ok() == Some(desired)
    };

    // Keep the standard documented example in place, with any inline note
    // moved to its own comment. Preserve line endings and other assignments.
    let mut candidate = String::new();
    let mut in_group = false;
    let header = format!("[{group}]");
    let example = format!("# {key} = {}", setting.toml_literal(Settings::default()));
    for line in source.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        let ending = &line[content.len()..];
        let trimmed = content.trim_start();
        if trimmed.starts_with('[') {
            in_group = trimmed.split('#').next().unwrap_or("").trim() == header;
        }
        if in_group && content.parse::<toml::Table>().is_ok_and(|t| t.len() == 1 && t.contains_key(key)) {
            candidate.push_str(&example);
            if let Some((_, note)) = content.split_once('#') {
                candidate.push_str(if ending.is_empty() { "\n" } else { ending });
                candidate.push('#');
                candidate.push_str(note);
            }
            candidate.push_str(ending);
        } else {
            candidate.push_str(line);
        }
    }
    if valid(&candidate) {
        return annotate_settings(&candidate);
    }

    // Inline/dotted tables need a structural edit, not a textual substitution.
    // Avoid dropping personal comments on unusual multiline assignments.
    let mut doc = source.parse::<toml_edit::DocumentMut>().map_err(|e| e.to_string())?;
    let table = doc.as_table_mut().get_mut(group)
        .and_then(toml_edit::Item::as_table_like_mut).ok_or("Expected settings table")?;
    table.remove(key);
    let output = doc.to_string();
    let comments = |text: &str| -> Vec<String> {
        text.lines().filter_map(|line| line.split_once('#').map(|(_, note)| note.trim_end().to_owned())).collect()
    };
    let mut retained = comments(&output);
    for note in comments(source) {
        let Some(index) = retained.iter().position(|other| other == &note) else {
            return Err("Reset would remove a configuration comment; file left intact".into());
        };
        retained.remove(index);
    }
    if !valid(&output) {
        return Err("Configuration reset changed other settings; file left intact".into());
    }
    annotate_settings(&output)
}

/// Edit only one known assignment, preserving other options and user comments.
/// Standard commented examples are activated in place whenever possible.
fn updated_settings(source: &str, change: Change) -> Result<(String, Settings), String> {
    let annotated = annotate_settings(source)?;
    let source = annotated.as_str();
    let mut desired = Settings::parse(source)?;
    desired.apply(change);
    let setting = change.setting();
    let (group, key) = setting.field();
    let literal = setting.toml_literal(desired);
    if literal == setting.toml_literal(Settings::default()) {
        return Ok((reset_setting(source, setting, desired)?, desired));
    }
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
    Ok((annotate_settings(&output)?, desired))
}

fn edit_config(path: &PathBuf, edit: impl FnOnce(&str) -> Result<String, String>) -> Result<String, String> {
    use super::file_io::{Target, Temp};
    use crate::text::SourceStamp;
    use std::sync::Arc;
    let parent = path.parent().ok_or("Configuration directory missing")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let target = match fs::symlink_metadata(path) {
        Ok(_) => Target::Existing(Arc::new(SourceStamp::capture(path).map_err(|e| e.to_string())?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Target::New(path.clone()),
        Err(e) => return Err(e.to_string()),
    };
    let permissions = target.verify()?;
    let before = read(path)?;
    let source = before.clone().unwrap_or_else(Settings::template);
    let output = edit(&source)?;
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
        if read(path)? != before {
            return Err("Configuration changed on disk; retry set".into());
        }
        match target {
            Target::New(_) => fs::hard_link(&data, path),
            Target::Existing(_) => fs::rename(&data, path),
        }.map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if let Ok(dir) = fs::File::open(parent) { let _ = dir.sync_all(); }
    }
    Ok(output)
}

impl ConfigFile<Settings> {
    /// Merge the most recent on-disk values before publishing one setting.
    pub fn persist(&mut self, change: Change) -> Result<Option<Settings>, String> {
        let Some(path) = self.path.clone() else { return Ok(None); };
        let mut external_change = false;
        let output = edit_config(&path, |source| {
            external_change = self.seen.as_ref() != Some(&Ok(Some(source.to_owned())));
            updated_settings(source, change).map(|(text, _)| text)
        })?;
        let settings = Settings::parse(&output)?;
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
    fn old_active_wrap_values_receive_current_comments_without_value_changes() {
        let old = "# personal\n[editor]\nwrap = \"char\" # keep\nwrap_width = 79\n\n# Interaction profile\n# Values: classic, edusel, vim\n# Default: \"classic\"\nprofile = \"edusel\"\n[hints]\n# Automatic prefix hints\n# Values: true, false\n# Default: true\n# enabled = true\n";
        let new = annotate_settings(old).unwrap();
        assert_eq!(Settings::parse(old).unwrap(), Settings::parse(&new).unwrap());
        assert!(new.contains("# Default: \"auto\"\nwrap = \"char\" # keep"));
        assert!(new.contains("# Default: 0\nwrap_width = 79"));
        assert!(new.contains("# ruler = \"auto\""));
        assert!(new.contains("# numbers = \"relative\""));
        assert_eq!(new.matches("# Interaction profile").count(), 1);
        assert_eq!(annotate_settings(&new).unwrap(), new);
    }

    #[test]
    fn migrated_settings_separate_generated_blocks_and_sections() {
        for newline in ["\n", "\r\n"] {
            let old = "[editor]\n# Visual wrapping (auto = file type)\n# Values: auto, off, word, char\n# Default: \"auto\"\nwrap = \"off\"\n# Manual wrap columns (0 = window)\n# Values: integer 0..10000 (0 = window)\n# Default: 0\nwrap_width = 0\n[hints]\n# personal comment\nenabled = true\n".replace('\n', newline);
            let new = annotate_settings(&old).unwrap();
            assert!(new.contains(&format!("wrap = \"off\"{newline}{newline}# Manual wrap columns")));
            // Check every generated block, independent of registry order.
            for setting in Setting::ALL {
                assert!(new.contains(&format!("{newline}{newline}# {}{newline}", setting.description())),
                    "missing separator before {}", setting.name());
            }
            assert!(new.contains(&format!("{newline}{newline}[hints]")));
            assert!(new.contains("# personal comment"));
            assert_eq!(Settings::parse(&new).unwrap(), Settings::parse(&old).unwrap());
            assert_eq!(annotate_settings(&new).unwrap(), new);
        }
        assert_eq!(annotate_settings(&Settings::template()).unwrap(), Settings::template());
    }

    #[test]
    fn old_commented_wrap_default_is_updated_and_personal_comments_survive() {
        let old = "[editor]\r\n# Visual line wrapping\r\n# Values: off, word, char\r\n# Default: \"off\"\r\n# wrap = \"off\"\r\n# wrap_width = 79 # personal example\r\n";
        let new = annotate_settings(old).unwrap();
        assert!(!new.contains("# wrap = \"off\""));
        assert!(new.contains("# wrap = \"auto\"\r\n"));
        assert!(new.contains("# wrap_width = 79 # personal example"));
        assert!(new.contains("# wrap_width = 0\r\n"));
        assert_eq!(annotate_settings(&new).unwrap(), new);
        assert!(annotate_settings("[editor]\nwrap = 12").is_err());
    }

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
    fn resetting_each_setting_restores_the_commented_template() {
        let defaults = Settings::default();
        for setting in Setting::ALL {
            let default = setting.current(defaults);
            let different = setting.choices().iter().find(|value| **value != default.as_str()).unwrap();
            let template = Settings::template();
            for newline in ["\n", "\r\n"] {
                let template = template.replace('\n', newline);
                let (active, _) = updated_settings(&template, setting.parse(different).unwrap()).unwrap();
                let (reset, snapshot) = updated_settings(&active, setting.parse(&default).unwrap()).unwrap();
                assert_eq!(snapshot, defaults);
                assert_eq!(reset, template, "{}", setting.name());
                let (again, _) = updated_settings(&reset, setting.parse(&default).unwrap()).unwrap();
                assert_eq!(again, reset);
            }
        }
    }

    #[test]
    fn resetting_preserves_inline_notes_and_other_explicit_defaults() {
        use crate::interaction::settings::WrapPolicy;
        for newline in ["\n", "\r\n"] {
            let old = "[editor]\nwrap = 'word' # keep this note\nwrap_width = 0 # explicit user default\nprofile = 'edusel'\n".replace('\n', newline);
            let (reset, snapshot) = updated_settings(&old, Change::Wrap(WrapPolicy::Auto)).unwrap();
            assert!(reset.contains(&format!("# wrap = \"auto\"{newline}# keep this note")));
            assert!(reset.contains("wrap_width = 0 # explicit user default"));
            assert!(reset.contains("profile = 'edusel'"));
            assert_eq!(snapshot.wrap, WrapPolicy::Auto);
            let table: toml::Table = reset.parse().unwrap();
            assert!(!table["editor"].as_table().unwrap().contains_key("wrap"));
            assert_eq!(annotate_settings(&reset).unwrap(), reset);
        }
        let (reset, snapshot) = updated_settings("editor = { wrap = 'off', wrap_width = 83 } # inline\n", Change::Wrap(WrapPolicy::Auto)).unwrap();
        assert!(reset.contains("# inline"));
        assert_eq!(snapshot.wrap_width, 83);
        assert_eq!(snapshot.wrap, WrapPolicy::Auto);
        let table: toml::Table = reset.parse().unwrap();
        assert!(!table["editor"].as_table().unwrap().contains_key("wrap"));
    }

    #[test]
    fn theme_setting_preserves_comments_and_is_validated() {
        use crate::presentation::theme::ThemeName;
        let old = "# personal note\n[editor]\nnumbers = 'off' # keep\n";
        let annotated = annotate_settings(old).unwrap();
        assert!(annotated.contains("# theme = \"edu_dark\""));
        assert_eq!(annotate_settings(&annotated).unwrap(), annotated);
        for name in ThemeName::NAMES {
            let theme = ThemeName::parse(name).unwrap();
            let (source, snapshot) = updated_settings(&annotated, Change::Theme(theme)).unwrap();
            assert_eq!(snapshot.theme, theme);
            assert_eq!(Settings::parse(&source).unwrap(), snapshot);
            assert!(source.contains("numbers = 'off' # keep"));
            assert!(source.contains("# personal note"));
        }
        assert!(Settings::parse("[editor]\ntheme = \"unknown\"").is_err());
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
        restarted.persist(Change::Wrap(WrapPolicy::Auto)).unwrap();
        let reset_source = fs::read_to_string(&path).unwrap();
        assert!(reset_source.contains("# wrap = \"auto\""));
        let table: toml::Table = reset_source.parse().unwrap();
        assert!(!table["editor"].as_table().unwrap().contains_key("wrap"));
        let mut after_reset = ConfigFile::<Settings>::disabled();
        after_reset.path = Some(path.clone());
        let snapshot = after_reset.initial().unwrap().unwrap();
        assert_eq!(snapshot.wrap, WrapPolicy::Auto);
        assert_eq!(snapshot.numbers, Numbers::Off);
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
        let migrated = fs::read_to_string(&path).unwrap();
        assert!(migrated.contains("# User comment"));
        assert!(migrated.contains("# wrap = \"auto\""));
        assert_eq!(Settings::parse(&migrated).unwrap().numbers, crate::interaction::settings::Numbers::Off);
        assert_eq!(annotate_settings(&migrated).unwrap(), migrated);
        fs::write(&path, "[editor]\nnumbers = 7").unwrap();
        assert!(file.initial().unwrap().is_err());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
