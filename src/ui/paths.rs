//! Contextual path completion, shared by open and save. Directory reads run
//! off the UI thread; changing the directory drops/cancels the old request.
use edutor::matching::{natural_cmp, rank};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
};

pub(super) fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

pub(super) fn expand(value: &str) -> PathBuf {
    if value == "~" {
        return home().unwrap_or_else(|| PathBuf::from(value));
    }
    if let Some(rest) = value.strip_prefix("~/")
        && let Some(home) = home()
    {
        return home.join(rest);
    }
    #[cfg(windows)]
    if let Some(rest) = value.strip_prefix("~\\")
        && let Some(home) = home()
    {
        return home.join(rest);
    }
    PathBuf::from(value)
}

pub(super) fn split(value: &str) -> (&str, &str) {
    if value == "~" {
        return ("~/", "");
    }
    let boundary = value
        .rfind(|ch| ch == '/' || cfg!(windows) && ch == '\\')
        .map_or(0, |i| i + 1);
    value.split_at(boundary)
}

struct Contents {
    entries: Vec<(String, bool)>,
    notice: String,
}

pub(super) struct Listing {
    directory: PathBuf,
    cancel: Arc<AtomicBool>,
    receiver: Option<Receiver<Contents>>,
    contents: Option<Contents>,
}
impl Drop for Listing {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Listing {
    fn start(directory: PathBuf) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let path = directory.clone();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            // Contextual completion lists one directory, not the recursive
            // project picker. There is a bounded working set for huge folders.
            const LIMIT: usize = 50_000;
            let mut entries = Vec::new();
            let mut notice = String::new();
            match fs::read_dir(path) {
                Ok(items) => {
                    for item in items {
                        if flag.load(Ordering::Relaxed) {
                            return;
                        }
                        let Ok(item) = item else { continue };
                        let Ok(name) = item.file_name().into_string() else {
                            continue;
                        };
                        if name.chars().any(char::is_control) {
                            continue;
                        }
                        if entries.len() == LIMIT {
                            notice = "Directory listing limited to 50000 entries".into();
                            break;
                        }
                        let Ok(kind) = item.file_type() else { continue };
                        let directory = kind.is_dir() || kind.is_symlink() && item.path().is_dir();
                        entries.push((name, directory));
                    }
                }
                Err(error) => notice = format!("Cannot list directory: {error}"),
            }
            if flag.load(Ordering::Relaxed) {
                return;
            }
            entries.sort_by(|(a, ad), (b, bd)| {
                ad.cmp(bd)
                    .then_with(|| natural_cmp(a, b))
                    .then_with(|| a.cmp(b))
            });
            let _ = sender.send(Contents { entries, notice });
        });
        Self {
            directory,
            cancel,
            receiver: Some(receiver),
            contents: None,
        }
    }

    fn directory(query: &str) -> PathBuf {
        let (prefix, _) = split(query);
        if prefix.is_empty() {
            PathBuf::from(".")
        } else {
            expand(prefix)
        }
    }
    pub fn matches(&self, query: &str) -> bool {
        self.directory == Self::directory(query)
    }
    pub fn update(slot: &mut Option<Self>, query: &str) {
        if slot.as_ref().is_none_or(|old| !old.matches(query)) {
            *slot = Some(Self::start(Self::directory(query)));
        }
    }

    pub fn tick(&mut self) -> bool {
        let Some(receiver) = &self.receiver else {
            return false;
        };
        match receiver.try_recv() {
            Ok(contents) => self.contents = Some(contents),
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.contents = Some(Contents {
                    entries: Vec::new(),
                    notice: "Directory listing stopped".into(),
                })
            }
        }
        self.receiver = None;
        true
    }

    pub fn loading(&self) -> bool {
        self.receiver.is_some()
    }

    pub fn notice(&self) -> &str {
        if self.loading() {
            "Reading directory…"
        } else {
            self.contents.as_ref().map_or("", |c| c.notice.as_str())
        }
    }

    pub fn candidates(&self, query: &str) -> Vec<String> {
        let (prefix, fragment) = split(query);
        let Some(contents) = &self.contents else {
            return Vec::new();
        };
        // Already naturally sorted by type and name. Bucket by match rank
        // inside each type; never use fuzzy or previous-query matches.
        let mut buckets: [Vec<String>; 6] = Default::default();
        for (name, directory) in &contents.entries {
            if name.starts_with('.') && !fragment.starts_with('.') {
                continue;
            }
            if let Some(r) = rank(name, fragment) {
                let value = format!("{prefix}{name}{}", if *directory { "/" } else { "" });
                buckets[usize::from(*directory) * 3 + usize::from(r)].push(value);
            }
        }
        buckets.into_iter().flatten().collect()
    }
}

pub(super) fn directory_input(value: &str) -> Option<String> {
    if !value.is_empty() && Path::new(&expand(value)).is_dir() {
        Some(if value.ends_with('/') {
            value.to_owned()
        } else {
            format!("{value}/")
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_only_the_last_path_component() {
        assert_eq!(split(""), ("", ""));
        assert_eq!(split("~/pyth"), ("~/", "pyth"));
        assert_eq!(split("abc def/file 1"), ("abc def/", "file 1"));
        assert_eq!(split("~"), ("~/", ""));
    }
    #[test]
    fn path_matching_rank_type_and_natural_order() {
        let listing = Listing {
            directory: PathBuf::from("."),
            cancel: Arc::new(AtomicBool::new(false)),
            receiver: None,
            contents: Some(Contents {
                entries: vec![
                    ("ab1".into(), false),
                    ("ab02".into(), false),
                    ("ab10".into(), false),
                    ("zab".into(), false),
                    ("ab".into(), true),
                    (".ab".into(), false),
                    ("a-b".into(), false),
                ],
                notice: String::new(),
            }),
        };
        let values = |q| listing.candidates(q);
        assert_eq!(values("AB"), ["ab1", "ab02", "ab10", "zab", "ab/"]);
        assert_eq!(values("ab1"), ["ab1", "ab10"]);
        assert_eq!(values(".ab"), [".ab"]);
        assert!(values("axb").is_empty());
    }
}
