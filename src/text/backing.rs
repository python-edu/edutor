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
        let builder = DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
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
    let current = fs::metadata(path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            TextError::SourceChanged
        } else {
            e.into()
        }
    })?;
    if !same_metadata(initial, &file.metadata()?)? || !same_metadata(initial, &current)? {
        return Err(TextError::SourceChanged);
    }
    Ok(())
}

fn same_metadata(a: &Metadata, b: &Metadata) -> io::Result<bool> {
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

/// Shared source identity for independently opened handles. The preview and
/// preparation worker must see the same source, not two versions of a path.
pub struct SourceStamp {
    path: PathBuf,
    initial: Metadata,
}

impl SourceStamp {
    pub(crate) fn open(path: &Path) -> Result<(Self, File)> {
        let path = path.to_owned();
        let regular_file =
            || io::Error::new(io::ErrorKind::InvalidInput, "source is not a regular file");
        if !fs::metadata(&path)?.is_file() {
            return Err(regular_file().into());
        }
        let file = File::open(&path)?;
        let initial = file.metadata()?;
        if !initial.is_file() {
            return Err(regular_file().into());
        }
        let stamp = Self { path, initial };
        stamp.verify(&file)?;
        Ok((stamp, file))
    }

    /// Capture the current regular-file identity for later conflict checks.
    pub fn capture(path: &Path) -> Result<Self> {
        Self::open(path).map(|(stamp, _)| stamp)
    }

    /// Tie a published name to the actual handle that wrote its contents.
    pub fn from_published_file(path: &Path, file: &File) -> Result<Self> {
        let initial = file.metadata()?;
        let stamp = Self {
            path: path.to_owned(),
            initial,
        };
        stamp.verify(file)?;
        Ok(stamp)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Check the exact source identity used by opening, without reading data.
    /// Missing paths and other I/O errors remain distinguishable.
    pub fn check_current(&self) -> Result<()> {
        if same_metadata(&self.initial, &fs::metadata(&self.path)?)? {
            Ok(())
        } else {
            Err(TextError::SourceChanged)
        }
    }

    pub(crate) fn len(&self) -> u64 {
        self.initial.len()
    }

    /// Independent seek position; cloning a File may share its offset.
    pub(crate) fn reopen(&self) -> Result<File> {
        let file = File::open(&self.path).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                TextError::SourceChanged
            } else {
                error.into()
            }
        })?;
        self.verify(&file)?;
        Ok(file)
    }

    pub(crate) fn verify(&self, file: &File) -> Result<()> {
        verify_source(file, &self.path, &self.initial)
    }
}
