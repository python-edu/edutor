//! One bounded, read-only preview job for the entire editor. Rapid selection
//! changes replace the desired request instead of queueing disk reads.
use crate::{
    document::DocumentVersion,
    text::{ByteOffset, ByteRange, TextBuffer},
};
use std::{
    fs::{self, OpenOptions},
    io::Read,
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

const MAX_BYTES: usize = 16 * 1024;
const MAX_ROWS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Key {
    pub path: PathBuf,
    pub version: Option<DocumentVersion>,
    pub opening: bool,
}

pub(super) enum Source {
    Disk,
    Snapshot(TextBuffer),
    Opening,
}

#[derive(Default)]
pub(super) struct Preview {
    desired: Option<Key>,
    pending: Option<Source>,
    running: Option<(Key, Receiver<Vec<String>>)>,
    result: Option<(Key, Vec<String>)>,
}

impl Preview {
    pub fn request(&mut self, target: Option<(Key, Source)>) -> bool {
        if self.desired.as_ref() == target.as_ref().map(|(key, _)| key) {
            return false;
        }
        let (key, source) = target.map_or((None, None), |(key, source)| (Some(key), Some(source)));
        self.desired = key;
        self.pending = source;
        self.result = None;
        true
    }

    pub fn loading(&self) -> bool {
        self.desired.is_some() && self.result.is_none()
    }

    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Some((key, receiver)) = &self.running {
            let result = match receiver.try_recv() {
                Ok(lines) => Some(lines),
                Err(TryRecvError::Disconnected) => Some(vec!["Preview unavailable".into()]),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(lines) = result {
                let key = key.clone();
                self.running = None;
                // Results are published only for the current identity. A
                // newer pending request always wins, even on A -> B -> A.
                if self.desired.as_ref() == Some(&key) && self.pending.is_none() {
                    self.result = Some((key, lines));
                    changed = true;
                }
            }
        }
        if self.running.is_none()
            && let (Some(key), Some(source)) = (self.desired.clone(), self.pending.take())
        {
            let (sender, receiver) = mpsc::channel();
            let path = key.path.clone();
            thread::spawn(move || {
                let _ = sender.send(read(&path, source));
            });
            self.running = Some((key, receiver));
        }
        changed
    }

    pub fn lines(&self, key: Option<&Key>) -> Vec<String> {
        let Some(key) = key else { return vec!["Choose a file".into()]; };
        let mut lines = vec![key.path.file_name().unwrap_or(key.path.as_os_str()).to_string_lossy().into_owned()];
        if let Some((result_key, content)) = &self.result
            && result_key == key && self.desired.as_ref() == Some(key)
        {
            lines.extend(content.iter().cloned());
        } else {
            lines.push("Reading preview…".into());
        }
        lines
    }
}

fn read(path: &std::path::Path, source: Source) -> Vec<String> {
    let result = match source {
        Source::Opening => return vec!["Document is still opening".into()],
        Source::Snapshot(text) => {
            let mut end = text.byte_len().min(MAX_BYTES as u64);
            let clipped = end < text.byte_len();
            let result = (|| {
                while !text.is_boundary(ByteOffset::new(end))? {
                    end -= 1;
                }
                text.read(ByteRange::from_bytes(0, end)?)
            })();
            return match result {
                Ok(value) => text_rows(&value, clipped),
                Err(_) => vec!["Preview unavailable".into()],
            };
        }
        Source::Disk => read_disk(path),
    };
    match result {
        Ok((bytes, clipped)) => decode(&bytes, clipped),
        Err(error) => vec![format!("Preview unavailable: {error}")],
    }
}

fn read_disk(path: &std::path::Path) -> std::io::Result<(Vec<u8>, bool)> {
    // Refuse special files and final-component symlinks. On Unix additionally
    // use nonblocking/no-follow open flags to guard a replacement race.
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64).read_to_end(&mut bytes)?;
    let clipped = metadata.len() > bytes.len() as u64;
    Ok((bytes, clipped))
}

fn decode(bytes: &[u8], clipped: bool) -> Vec<String> {
    let value = match std::str::from_utf8(bytes) {
        Ok(value) => value,
        Err(error) if clipped && error.error_len().is_none() =>
            std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or(""),
        Err(_) => return vec!["Binary or non-UTF-8 file".into()],
    };
    text_rows(value, clipped)
}

fn text_rows(value: &str, clipped: bool) -> Vec<String> {
    if value.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
        return vec!["Binary or non-UTF-8 file".into()];
    }
    if value.is_empty() {
        return vec!["Empty file".into()];
    }
    let mut rows = value.lines();
    let mut result: Vec<_> = rows.by_ref().take(MAX_ROWS - 1).map(str::to_owned).collect();
    if clipped || rows.next().is_some() {
        result.push("…".into());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_unicode_and_binary_previews() {
        assert_eq!(decode(b"first\nsecond", false), ["first", "second"]);
        assert_eq!(decode(b"hello\0", false), ["Binary or non-UTF-8 file"]);
        assert_eq!(decode(b"abc\xf0\x9f", true), ["abc", "…"]);
        assert_eq!(decode(b"abc\xf0\x9f", false), ["Binary or non-UTF-8 file"]);
        let text = "line\n".repeat(1000);
        let rows = text_rows(&text, false);
        assert_eq!(rows.len(), MAX_ROWS);
        assert_eq!(rows.last().unwrap(), "…");
        let text = TextBuffer::from(format!("{}界{}", "a".repeat(MAX_BYTES-1), "b".repeat(100)).as_str());
        let rows = read(std::path::Path::new("unused"), Source::Snapshot(text));
        assert_eq!(rows[0].len(), MAX_BYTES-1);
        assert_eq!(rows[1], "…");
    }

    #[test]
    fn disk_preview_reads_at_most_the_limit_and_rejects_non_files() {
        let path = std::env::temp_dir().join(format!(
            "edutor-preview-test-{}-{:?}", std::process::id(), thread::current().id()));
        fs::create_dir(&path).unwrap();
        let file = path.join("large.txt");
        fs::write(&file, vec![b'x'; MAX_BYTES * 8]).unwrap();
        let (bytes, clipped) = read_disk(&file).unwrap();
        assert_eq!(bytes.len(), MAX_BYTES);
        assert!(clipped);
        assert!(read_disk(&path).is_err());
        #[cfg(unix)]
        {
            let link = path.join("link");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert!(read_disk(&link).is_err());
        }
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn stale_job_never_replaces_new_focus_and_pending_work_is_coalesced() {
        let key = |name: &str| Key { path: name.into(), version: None, opening: false };
        let mut preview = Preview::default();
        let a = key("a"); let b = key("b"); let c = key("c");
        let (tx, rx) = mpsc::channel();
        preview.desired = Some(a.clone());
        preview.running = Some((a, rx));
        preview.request(Some((b, Source::Snapshot(TextBuffer::from("obsolete")))));
        preview.request(Some((c.clone(), Source::Snapshot(TextBuffer::from("latest")))));
        tx.send(vec!["OLD".into()]).unwrap();
        preview.tick();
        assert!(!preview.lines(Some(&c)).iter().any(|s| s == "OLD"));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while preview.loading() {
            assert!(std::time::Instant::now() < deadline);
            preview.tick();
            thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(preview.lines(Some(&c)), ["c", "latest"]);
        preview.request(None);
        assert_eq!(preview.lines(None), ["Choose a file"]);
    }
}
