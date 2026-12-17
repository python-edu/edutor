//! Immutable bytes backing the piece tree. Disk snapshots own their temporary
//! files and are retained for as long as any revision refers to them.
use super::{Result, TextError};
use std::{
    fs::{self, DirBuilder, File, Metadata, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
};

pub(super) enum Backing {
    Memory(Box<[u8]>),
    Disk(PrivateSnapshot),
}

impl Backing {
    /// Memory slices need no allocation. Disk reads allocate at most a piece;
    /// release the file lock before calling code outside this module.
    pub(super) fn with_bytes<T>(
        &self,
        start: u64,
        len: usize,
        use_bytes: impl FnOnce(&[u8]) -> Result<T>,
    ) -> Result<T> {
        match self {
            Self::Memory(bytes) => {
                let start = usize::try_from(start).map_err(|_| TextError::TooLarge)?;
                let end = start.checked_add(len).ok_or(TextError::TooLarge)?;
                let bytes = bytes
                    .get(start..end)
                    .ok_or_else(|| io::Error::other("invalid memory piece"))?;
                use_bytes(bytes)
            }
            Self::Disk(snapshot) => {
                let mut bytes = vec![0; len];
                {
                    let mut file = snapshot.lock()?;
                    file.seek(SeekFrom::Start(start))?;
                    file.read_exact(&mut bytes)?;
                }
                use_bytes(&bytes)
            }
        }
    }
}

/// Delete only the private file and directory created by this instance.
/// Do not recursively remove unrelated paths.
struct SnapshotDirectory(PathBuf);

impl Drop for SnapshotDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("data"));
        let _ = fs::remove_dir(&self.0);
    }
}

pub(super) struct PrivateSnapshot {
    // Drop the file before its directory (also important on Windows).
    file: Mutex<File>,
    _directory: SnapshotDirectory,
}

impl PrivateSnapshot {
    pub(super) fn create(root: &Path) -> Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        let directory = loop {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("edutor-snapshot-{}-{number}", std::process::id()));
            match builder.create(&path) {
                Ok(()) => break SnapshotDirectory(path),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        };
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(directory.0.join("data"))?;
        Ok(Self {
            file: Mutex::new(file),
            _directory: directory,
        })
    }

    pub(super) fn lock(&self) -> Result<MutexGuard<'_, File>> {
        self.file
            .lock()
            .map_err(|_| io::Error::other("snapshot file lock poisoned").into())
    }
}

/// Metadata comparison detects normal concurrent writes, replacement and
/// truncation. It is not a transactional filesystem snapshot guarantee.
pub(super) fn verify_source(file: &File, path: &Path, initial: &Metadata) -> Result<()> {
    fn same(a: &Metadata, b: &Metadata) -> io::Result<bool> {
        let equal = a.len() == b.len() && a.modified()? == b.modified()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Ok(equal
                && a.dev() == b.dev()
                && a.ino() == b.ino()
                && a.ctime() == b.ctime()
                && a.ctime_nsec() == b.ctime_nsec())
        }
        #[cfg(not(unix))]
        Ok(equal)
    }
    let current = fs::metadata(path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            TextError::SourceChanged
        } else {
            e.into()
        }
    })?;
    if !same(initial, &file.metadata()?)? || !same(initial, &current)? {
        return Err(TextError::SourceChanged);
    }
    Ok(())
}
