//! Experimental persistent text storage. Byte offsets must be UTF-8 boundaries.
//! Leaves refer to immutable backing data; internal nodes index bytes and LF.
use std::{
    fs::{File, OpenOptions},
    io::{self, BufReader, Read, Seek, SeekFrom, Write},
    ops::Range,
    path::Path,
    sync::{Arc, Mutex},
};

const CHUNK: usize = 64 * 1024;
type Link = Option<Arc<Node>>;

enum Backing {
    Memory(Box<[u8]>),
    Disk(Mutex<File>),
}

impl Backing {
    fn read(&self, start: u64, len: usize) -> io::Result<Vec<u8>> {
        match self {
            Self::Memory(bytes) => Ok(bytes[start as usize..start as usize + len].to_vec()),
            Self::Disk(file) => {
                let mut file = file.lock().map_err(|_| io::Error::other("poisoned file"))?;
                file.seek(SeekFrom::Start(start))?;
                let mut bytes = vec![0; len];
                file.read_exact(&mut bytes)?;
                Ok(bytes)
            }
        }
    }
}

struct Piece {
    backing: Arc<Backing>,
    start: u64,
    len: usize,
}

enum Kind {
    Leaf(Piece),
    Branch(Arc<Node>, Arc<Node>),
}

struct Node {
    kind: Kind,
    bytes: u64,
    lf: u64,
    height: u32,
}

fn count_lf(bytes: &[u8]) -> u64 {
    bytes.iter().filter(|&&b| b == b'\n').count() as u64
}

fn leaf(backing: Arc<Backing>, start: u64, bytes: &[u8]) -> Arc<Node> {
    Arc::new(Node {
        kind: Kind::Leaf(Piece {
            backing,
            start,
            len: bytes.len(),
        }),
        bytes: bytes.len() as u64,
        lf: count_lf(bytes),
        height: 1,
    })
}

fn branch(a: Arc<Node>, b: Arc<Node>) -> Arc<Node> {
    Arc::new(Node {
        bytes: a.bytes + b.bytes,
        lf: a.lf + b.lf,
        height: 1 + a.height.max(b.height),
        kind: Kind::Branch(a, b),
    })
}

fn children(node: &Node) -> (Arc<Node>, Arc<Node>) {
    match &node.kind {
        Kind::Branch(a, b) => (a.clone(), b.clone()),
        Kind::Leaf(_) => unreachable!("only branches can be unbalanced"),
    }
}

// Rebalance after concatenating two adjacent subtrees.
fn balance(a: Arc<Node>, b: Arc<Node>) -> Arc<Node> {
    if a.height > b.height + 1 {
        let (l, r) = children(&a);
        if l.height >= r.height {
            branch(l, branch(r, b))
        } else {
            let (rl, rr) = children(&r);
            branch(branch(l, rl), branch(rr, b))
        }
    } else if b.height > a.height + 1 {
        let (l, r) = children(&b);
        if r.height >= l.height {
            branch(branch(a, l), r)
        } else {
            let (ll, lr) = children(&l);
            branch(branch(a, ll), branch(lr, r))
        }
    } else {
        branch(a, b)
    }
}

fn concat(a: Arc<Node>, b: Arc<Node>) -> Arc<Node> {
    if a.height > b.height + 1 {
        let (l, r) = children(&a);
        balance(l, concat(r, b))
    } else if b.height > a.height + 1 {
        let (l, r) = children(&b);
        balance(concat(a, l), r)
    } else {
        branch(a, b)
    }
}

fn join(a: Link, b: Link) -> Link {
    match (a, b) {
        (Some(a), Some(b)) => Some(concat(a, b)),
        (a, None) | (None, a) => a,
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn split(node: Link, offset: u64) -> io::Result<(Link, Link)> {
    let Some(node) = node else {
        return if offset == 0 {
            Ok((None, None))
        } else {
            Err(invalid("offset"))
        };
    };
    if offset == 0 {
        return Ok((None, Some(node)));
    }
    if offset == node.bytes {
        return Ok((Some(node), None));
    }
    if offset > node.bytes {
        return Err(invalid("offset"));
    }
    match &node.kind {
        Kind::Branch(a, b) => {
            if offset < a.bytes {
                let (l, r) = split(Some(a.clone()), offset)?;
                Ok((l, join(r, Some(b.clone()))))
            } else {
                let (l, r) = split(Some(b.clone()), offset - a.bytes)?;
                Ok((join(Some(a.clone()), l), r))
            }
        }
        Kind::Leaf(p) => {
            let bytes = p.backing.read(p.start, p.len)?;
            let index = offset as usize;
            if !std::str::from_utf8(&bytes)
                .map_err(io::Error::other)?
                .is_char_boundary(index)
            {
                return Err(invalid("offset is not a UTF-8 boundary"));
            }
            Ok((
                Some(leaf(p.backing.clone(), p.start, &bytes[..index])),
                Some(leaf(p.backing.clone(), p.start + offset, &bytes[index..])),
            ))
        }
    }
}

fn build(leaves: &[Arc<Node>]) -> Link {
    match leaves.len() {
        0 => None,
        1 => Some(leaves[0].clone()),
        n => join(build(&leaves[..n / 2]), build(&leaves[n / 2..])),
    }
}

fn nth_lf(node: &Node, n: u64) -> io::Result<u64> {
    match &node.kind {
        Kind::Branch(a, b) if n < a.lf => nth_lf(a, n),
        Kind::Branch(a, b) => Ok(a.bytes + nth_lf(b, n - a.lf)?),
        Kind::Leaf(p) => {
            let bytes = p.backing.read(p.start, p.len)?;
            let mut remaining = n;
            for (i, &byte) in bytes.iter().enumerate() {
                if byte == b'\n' {
                    if remaining == 0 {
                        return Ok(i as u64);
                    }
                    remaining -= 1;
                }
            }
            Err(invalid("LF index"))
        }
    }
}

// Visit only intersecting nodes, without materializing the document.
fn write_range(node: &Node, range: Range<u64>, out: &mut impl Write) -> io::Result<()> {
    if range.is_empty() {
        return Ok(());
    }
    match &node.kind {
        Kind::Branch(a, b) => {
            if range.start < a.bytes {
                write_range(a, range.start..range.end.min(a.bytes), out)?;
            }
            if range.end > a.bytes {
                write_range(
                    b,
                    range.start.saturating_sub(a.bytes)..range.end - a.bytes,
                    out,
                )?;
            }
            Ok(())
        }
        Kind::Leaf(p) => {
            let bytes = p
                .backing
                .read(p.start + range.start, (range.end - range.start) as usize)?;
            out.write_all(&bytes)
        }
    }
}

/// A cheap, immutable revision. Cloning shares every unchanged node.
#[derive(Clone, Default)]
pub struct Text {
    root: Link,
}

impl Text {
    pub fn from_text(text: &str) -> Self {
        let backing = Arc::new(Backing::Memory(text.as_bytes().into()));
        let mut leaves = Vec::new();
        let mut start = 0;
        while start < text.len() {
            let mut end = (start + CHUNK).min(text.len());
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            leaves.push(leaf(
                backing.clone(),
                start as u64,
                &text.as_bytes()[start..end],
            ));
            start = end;
        }
        Self {
            root: build(&leaves),
        }
    }

    /// Copy the source to a new, caller-owned snapshot path. The path must not
    /// be modified while revisions exist. On failure, remove only our new file.
    /// This prototype detects common concurrent changes during copying, not
    /// every possible race. It is not a production save/watch implementation.
    pub fn snapshot_file(source: &Path, snapshot: &Path) -> io::Result<Self> {
        let mut input = File::open(source)?;
        let before = input.metadata()?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut output = options.open(snapshot)?;
        let result = (|| {
            let copied = io::copy(&mut input, &mut output)?;
            let after = input.metadata()?;
            if copied != before.len()
                || before.len() != after.len()
                || before.modified()? != after.modified()?
            {
                return Err(io::Error::other("source changed during snapshot"));
            }
            Self::index_snapshot(output.try_clone()?, copied)
        })();
        drop(output);
        if result.is_err() {
            let _ = std::fs::remove_file(snapshot);
        }
        result
    }

    /// Index a caller-owned, already materialized private snapshot without
    /// duplicating its contents. The caller must prevent modification of this
    /// backing file for the lifetime of every revision and manage its cleanup.
    pub fn from_private_snapshot(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let before = file.metadata()?;
        let text = Self::index_snapshot(file.try_clone()?, before.len())?;
        let after = file.metadata()?;
        if before.len() != after.len() || before.modified()? != after.modified()? {
            return Err(io::Error::other("private snapshot changed during indexing"));
        }
        Ok(text)
    }

    fn index_snapshot(mut file: File, len: u64) -> io::Result<Self> {
        file.seek(SeekFrom::Start(0))?;
        let backing = Arc::new(Backing::Disk(Mutex::new(file.try_clone()?)));
        let mut reader = BufReader::new(&mut file);
        let mut leaves = Vec::new();
        let mut start = 0;
        while start < len {
            let mut bytes = vec![0; (len - start).min(CHUNK as u64) as usize];
            reader.read_exact(&mut bytes)?;
            loop {
                match std::str::from_utf8(&bytes) {
                    Ok(_) => break,
                    Err(err) if err.error_len().is_none() && start + (bytes.len() as u64) < len => {
                        let mut next = [0];
                        reader.read_exact(&mut next)?;
                        bytes.push(next[0]);
                    }
                    Err(err) => return Err(io::Error::new(io::ErrorKind::InvalidData, err)),
                }
            }
            leaves.push(leaf(backing.clone(), start, &bytes));
            start += bytes.len() as u64;
        }
        Ok(Self {
            root: build(&leaves),
        })
    }

    pub fn len(&self) -> u64 {
        self.root.as_ref().map_or(0, |n| n.bytes)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A trailing LF creates an empty final logical line; even empty text has one line.
    pub fn line_count(&self) -> u64 {
        1 + self.root.as_ref().map_or(0, |n| n.lf)
    }

    pub fn line_start(&self, line: u64) -> io::Result<u64> {
        if line == 0 {
            return Ok(0);
        }
        if line >= self.line_count() {
            return Err(invalid("line index"));
        }
        Ok(nth_lf(self.root.as_ref().unwrap(), line - 1)? + 1)
    }

    pub fn line_range(&self, line: u64) -> io::Result<Range<u64>> {
        Ok(self.line_start(line)?..if line + 1 == self.line_count() {
            self.len()
        } else {
            self.line_start(line + 1)?
        })
    }

    /// Byte ranges, including partial UTF-8, may be read. Edits must be aligned.
    pub fn write_range(&self, range: Range<u64>, out: &mut impl Write) -> io::Result<()> {
        if range.start > range.end || range.end > self.len() {
            return Err(invalid("range"));
        }
        if let Some(node) = &self.root {
            write_range(node, range, out)?;
        }
        Ok(())
    }

    pub fn read_range(&self, range: Range<u64>) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.write_range(range, &mut bytes)?;
        Ok(bytes)
    }

    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        self.write_range(0..self.len(), out)
    }

    /// Atomic at the revision level: errors leave the old root unchanged.
    pub fn replace(&self, range: Range<u64>, text: &str) -> io::Result<Self> {
        if range.start > range.end || range.end > self.len() {
            return Err(invalid("range"));
        }
        let (left, rest) = split(self.root.clone(), range.start)?;
        let (_, right) = split(rest, range.end - range.start)?;
        Ok(Self {
            root: join(join(left, Self::from_text(text).root), right),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn assert_invariants(node: &Node) {
        match &node.kind {
            Kind::Leaf(piece) => {
                let bytes = piece.backing.read(piece.start, piece.len).unwrap();
                assert!(!bytes.is_empty());
                assert!(std::str::from_utf8(&bytes).is_ok());
                assert_eq!(node.bytes, bytes.len() as u64);
                assert_eq!(node.lf, count_lf(&bytes));
                assert_eq!(node.height, 1);
            }
            Kind::Branch(a, b) => {
                assert!(a.height.abs_diff(b.height) <= 1);
                assert_eq!(node.height, 1 + a.height.max(b.height));
                assert_eq!(node.bytes, a.bytes + b.bytes);
                assert_eq!(node.lf, a.lf + b.lf);
                assert_invariants(a);
                assert_invariants(b);
            }
        }
    }

    fn assert_text(text: &Text, expected: &str) {
        assert_eq!(text.len(), expected.len() as u64);
        assert_eq!(text.read_range(0..text.len()).unwrap(), expected.as_bytes());
        let starts: Vec<_> = std::iter::once(0)
            .chain(
                expected
                    .bytes()
                    .enumerate()
                    .filter(|&(_, b)| b == b'\n')
                    .map(|(i, _)| i + 1),
            )
            .collect();
        assert_eq!(text.line_count(), starts.len() as u64);
        // Check every line in small documents and a deterministic sample in large ones.
        let stride = (starts.len() / 128).max(1);
        for (i, start) in starts.iter().enumerate().step_by(stride) {
            assert_eq!(text.line_start(i as u64).unwrap(), *start as u64);
            let end = starts.get(i + 1).copied().unwrap_or(expected.len());
            assert_eq!(
                text.line_range(i as u64).unwrap(),
                *start as u64..end as u64
            );
        }
        if let Some(node) = &text.root {
            assert_invariants(node);
        }
    }

    #[test]
    fn empty_crlf_and_unicode() {
        let empty = Text::default();
        assert_text(&empty, "");
        let text = empty.replace(0..0, "α🙂\r\nż\n").unwrap();
        assert_text(&text, "α🙂\r\nż\n");
        assert!(text.replace(1..1, "!").is_err());
        assert!(text.replace(0..3, "!").is_err());
        assert!(text.replace(20..20, "!").is_err());
        assert_text(&text.replace(0..text.len(), "").unwrap(), "");
        assert_text(&empty, "");
        assert!(text.line_start(text.line_count()).is_err());
    }

    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "edutor-piece-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn disk_snapshot_and_multibyte_chunk_boundary() {
        let dir = TempDir::new();
        let source = dir.0.join("source");
        let snapshot = dir.0.join("snapshot");
        let expected = format!("{}🙂\r\n{}\n", "a".repeat(CHUNK - 1), "ż".repeat(CHUNK));
        std::fs::write(&source, &expected).unwrap();
        let text = Text::snapshot_file(&source, &snapshot).unwrap();
        assert_text(&text, &expected);
        assert!(Text::snapshot_file(&source, &snapshot).is_err());
        std::fs::write(&source, "external change").unwrap();
        std::fs::rename(&source, dir.0.join("renamed")).unwrap();
        let edited = text
            .replace((CHUNK - 1) as u64..(CHUNK + 3) as u64, "new\n")
            .unwrap();
        let mut oracle = expected.clone();
        oracle.replace_range(CHUNK - 1..CHUNK + 3, "new\n");
        assert_text(&edited, &oracle);
        assert_text(&text, &expected);
    }

    #[test]
    fn rejects_invalid_utf8_and_preserves_existing_snapshot() {
        let dir = TempDir::new();
        let source = dir.0.join("source");
        let snapshot = dir.0.join("snapshot");
        std::fs::write(&source, [0xff]).unwrap();
        assert!(Text::snapshot_file(&source, &snapshot).is_err());
        assert!(!snapshot.exists());
        std::fs::write(&snapshot, "existing").unwrap();
        assert!(Text::snapshot_file(&source, &snapshot).is_err());
        assert_eq!(std::fs::read(&snapshot).unwrap(), b"existing");
    }

    #[test]
    fn randomized_replacements_keep_revisions_and_indexes() {
        let mut word = 177u64;
        let mut random = |bound: usize| {
            word = word.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((word >> 32) as usize) % bound
        };
        let mut oracle = "zą🙂\n".repeat(12_000);
        let mut text = Text::from_text(&oracle);
        let old = text.clone();
        let old_expected = oracle.clone();
        for step in 0..3_000 {
            let mut a = random(oracle.len() + 1);
            while !oracle.is_char_boundary(a) {
                a -= 1;
            }
            let mut b = (a + random(64)).min(oracle.len());
            while !oracle.is_char_boundary(b) {
                b -= 1;
            }
            let insertion = ["", "🙂", "abc", "\r\n", "ż\nww", "1234567890"][random(6)];
            text = text.replace(a as u64..b as u64, insertion).unwrap();
            oracle.replace_range(a..b, insertion);
            if step % 100 == 0 || step == 2999 {
                assert_text(&text, &oracle);
            }
        }
        assert_text(&old, &old_expected);
    }

    #[test]
    fn large_multiline_replacement_crosses_many_leaves() {
        let expected = "aa\n".repeat(CHUNK * 4);
        let text = Text::from_text(&expected);
        let inserted = "🙂\r\nż";
        let edited = text
            .replace(1_000..(CHUNK * 8 + 5) as u64, inserted)
            .unwrap();
        let mut oracle = expected.clone();
        oracle.replace_range(1_000..CHUNK * 8 + 5, inserted);
        assert_text(&edited, &oracle);
        assert_text(&text, &expected);
    }

    #[test]
    fn growth_at_both_ends_remains_balanced() {
        let mut text = Text::default();
        for i in 0..10_000 {
            let pos = if i % 2 == 0 { 0 } else { text.len() };
            text = text.replace(pos..pos, "x").unwrap();
        }
        assert_text(&text, &"x".repeat(10_000));
        assert!(text.root.unwrap().height < 25);
    }
}
