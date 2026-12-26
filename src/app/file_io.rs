//! File lifecycle workers. No terminal or key bindings; immutable document
//! revisions, checked source identity and same-directory atomic publication.
use crate::{
    document::DocumentSnapshot,
    text::{SourceStamp, TextBuffer, TextError},
};
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

pub(super) enum Target {
    New(PathBuf),
    Existing(Arc<SourceStamp>),
}
impl Target {
    pub fn path(&self) -> &Path {
        match self {
            Self::New(path) => path,
            Self::Existing(stamp) => stamp.path(),
        }
    }

    /// The observed target is a precondition, not permission to overwrite
    /// a subsequent revision of the same path.
    pub(super) fn verify(&self) -> Result<Option<fs::Permissions>, String> {
        let path = self.path();
        match self {
            Self::New(_) => match fs::symlink_metadata(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                Ok(_) => Err("Target already exists; choose Save As and confirm".into()),
                Err(e) => Err(e.to_string()),
            },
            Self::Existing(expected) => {
                let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
                if !meta.is_file() || meta.file_type().is_symlink() {
                    return Err("Not a regular file, or symbolic link; use Save As".into());
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if meta.nlink() != 1 {
                        return Err("File has hard links; use Save As".into());
                    }
                }
                if meta.permissions().readonly() {
                    return Err("Target is read-only; use Save As".into());
                }
                // Access through a writable handle, not merely permission bits:
                // atomic rename alone might bypass the target's write access.
                OpenOptions::new()
                    .write(true)
                    .open(path)
                    .map_err(|e| e.to_string())?;
                expected
                    .check_current()
                    .map_err(|e| format!("Disk conflict: {e}; use Save As"))?;
                Ok(Some(meta.permissions()))
            }
        }
    }
}

pub(super) struct Temp(PathBuf);
impl Temp {
    pub(super) fn new(parent: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let builder = DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = parent.join(format!(".edutor-save-{}-{n}", std::process::id()));
            match builder.create(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
    }
    pub(super) fn data(&self) -> PathBuf {
        self.0.join("data")
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.data());
        let _ = fs::remove_dir(&self.0);
    }
}

pub(super) struct Saved {
    pub snapshot: DocumentSnapshot,
    pub source: Arc<SourceStamp>,
}

/// Stream the snapshot into a private sibling, then publish. New names
/// use an atomic no-clobber link; no truncate-in-place fallback. Existing
/// files are checked both before writing and immediately before rename.
/// Portable metadata checks are optimistic, not an OS-wide CAS/lock.
pub(super) fn save(target: Target, snapshot: DocumentSnapshot) -> Result<Saved, String> {
    let path = target.path().to_owned();
    let permissions = target.verify()?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = Temp::new(parent).map_err(|e| e.to_string())?;
    let data = temp.data();
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(&data).map_err(|e| e.to_string())?;
    let mut out = BufWriter::new(file);
    snapshot
        .text()
        .write_to(&mut out)
        .map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    if let Some(permissions) = permissions {
        out.get_ref()
            .set_permissions(permissions)
            .map_err(|e| e.to_string())?;
    }
    out.get_ref().sync_all().map_err(|e| e.to_string())?;
    let file = out.into_inner().map_err(|e| e.to_string())?;
    let written = file.metadata().map_err(|e| e.to_string())?;
    target.verify()?;
    match &target {
        Target::New(_) => fs::hard_link(&data, &path),
        Target::Existing(_) => fs::rename(&data, &path),
    }
    .map_err(|e| e.to_string())?;
    drop(temp); // unlink the temporary name before capturing the new ctime.
    let after = file
        .metadata()
        .map_err(|e| format!("File published; verification failed: {e}"))?;
    if written.len() != after.len() || written.modified().ok() != after.modified().ok() {
        return Err("File published but changed immediately afterwards; document retained".into());
    }
    let source = SourceStamp::from_published_file(&path, &file)
        .map_err(|e| format!("File published but verification failed: {e}"))?;
    // Directory sync is best effort, not a cross-platform durability claim.
    #[cfg(unix)]
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(Saved {
        snapshot,
        source: Arc::new(source),
    })
}

pub(super) enum Watch {
    Unchanged,
    Missing,
    Conflict,
    Failed(String),
    Reloaded(TextBuffer, Arc<SourceStamp>),
}

/// Called only on a worker; clean documents can be prepared for reload while
/// the previous revision stays displayed and editable.
pub(super) fn watch(source: Arc<SourceStamp>, clean: bool) -> Watch {
    match source.check_current() {
        Ok(()) => Watch::Unchanged,
        Err(TextError::Io(e)) if e.kind() == io::ErrorKind::NotFound => Watch::Missing,
        Err(TextError::SourceChanged) if !clean => Watch::Conflict,
        Err(TextError::SourceChanged) => {
            let result = super::opening::cache_directory()
                .map_err(|e| e.to_string())
                .and_then(|cache| {
                    TextBuffer::snapshot_with_stamp(source.path(), &cache)
                        .map_err(|e| e.to_string())
                });
            match result {
                Ok((text, stamp)) => Watch::Reloaded(text, stamp),
                Err(e) => Watch::Failed(e),
            }
        }
        Err(e) => Watch::Failed(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Document, DocumentId, HistoryLimits};

    #[test]
    fn checked_publication_and_conflict() {
        let base = Temp::new(&std::env::temp_dir()).unwrap();
        let path = base.data();
        let doc = Document::new(
            DocumentId(1),
            TextBuffer::from("first\r\n"),
            HistoryLimits::default(),
        );
        let saved = save(Target::New(path.clone()), doc.snapshot()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first\r\n");
        assert!(saved.source.check_current().is_ok());
        assert!(save(Target::New(path.clone()), doc.snapshot()).is_err());
        let doc = Document::new(
            DocumentId(1),
            TextBuffer::from("second\n"),
            HistoryLimits::default(),
        );
        let saved = save(Target::Existing(saved.source), doc.snapshot()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second\n");
        fs::write(&path, "other program").unwrap();
        assert!(save(Target::Existing(saved.source), doc.snapshot()).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"other program");
        assert_eq!(fs::read_dir(&base.0).unwrap().count(), 1);
    }
}
