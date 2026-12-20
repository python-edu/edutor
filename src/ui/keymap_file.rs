//! User keymap lifecycle. Only validated complete snapshots reach dispatch.
use edutor::interaction::keymap::Keymap;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

const LIMIT: u64 = 256 * 1024;
type Snapshot = Result<Option<String>, String>;

fn path() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| super::paths::home().map(|p| p.join(".config")))
    }?;
    Some(base.join("edutor").join("keymaps.toml"))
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

fn create_template(path: &PathBuf) -> Result<(), String> {
    fs::create_dir_all(path.parent().expect("config directory")).map_err(|e| e.to_string())?;
    match OpenOptions::new().create_new(true).write(true).open(path) {
        Ok(mut file) => file
            .write_all(Keymap::template().as_bytes())
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) struct KeymapFile {
    path: Option<PathBuf>,
    seen: Option<Snapshot>,
    next: Instant,
    worker: Option<Receiver<Snapshot>>,
}
impl KeymapFile {
    pub fn new() -> Self {
        Self {
            path: path(),
            seen: None,
            next: Instant::now(),
            worker: None,
        }
    }

    fn accept(&mut self, snapshot: Snapshot) -> Option<Result<Keymap, String>> {
        if self.seen.as_ref() == Some(&snapshot) {
            return None;
        }
        self.seen = Some(snapshot.clone());
        Some(
            match snapshot {
                Ok(Some(text)) => Keymap::parse(&text),
                Ok(None) => Ok(Keymap::default()),
                Err(e) => Err(e),
            }
            .map_err(|e| format!("Keymaps: {}", e.lines().collect::<Vec<_>>().join(" "))),
        )
    }

    pub fn initial(&mut self) -> Option<Result<Keymap, String>> {
        let path = self.path.as_ref()?;
        let initial = match read(path) {
            Ok(None) => create_template(path).and_then(|_| read(path)),
            other => other,
        };
        self.accept(initial)
    }

    pub fn tick(&mut self) -> Option<Result<Keymap, String>> {
        if let Some(worker) = &self.worker {
            let snapshot = match worker.try_recv() {
                Ok(snapshot) => snapshot,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Err("Keymap reader stopped".into()),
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
