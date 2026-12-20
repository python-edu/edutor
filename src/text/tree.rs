//! Persistent AVL piece tree. Cached byte and LF counts make queries independent
//! of the number of preceding lines; unchanged branches are shared by revisions.
use super::{ByteOffset, Result, TextError, backing::Backing};
use std::{ops::Range, sync::Arc};

pub(super) const CHUNK: usize = 64 * 1024;
pub(super) type Link = Option<Arc<Node>>;

struct Piece {
    backing: Arc<Backing>,
    start: u64,
}

enum Kind {
    Leaf(Piece),
    Branch(Arc<Node>, Arc<Node>),
}

pub(super) struct Node {
    kind: Kind,
    pub(super) bytes: u64,
    pub(super) lf: u64,
    height: u32,
}

fn count_lf(bytes: &[u8]) -> u64 {
    bytes.iter().filter(|&&b| b == b'\n').count() as u64
}

pub(super) fn leaf(backing: Arc<Backing>, start: u64, bytes: &[u8]) -> Arc<Node> {
    debug_assert!(!bytes.is_empty());
    Arc::new(Node {
        kind: Kind::Leaf(Piece { backing, start }),
        bytes: bytes.len() as u64,
        lf: count_lf(bytes),
        height: 1,
    })
}

fn branch(a: Arc<Node>, b: Arc<Node>) -> Arc<Node> {
    // Callers check total length before joining; subtree sums cannot exceed it.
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
        Kind::Leaf(_) => unreachable!("only branches can require rebalancing"),
    }
}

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

pub(super) fn join(a: Link, b: Link) -> Link {
    match (a, b) {
        (Some(a), Some(b)) => Some(concat(a, b)),
        (a, None) | (None, a) => a,
    }
}

pub(super) fn build(leaves: &[Arc<Node>]) -> Link {
    match leaves.len() {
        0 => None,
        1 => Some(leaves[0].clone()),
        n => join(build(&leaves[..n / 2]), build(&leaves[n / 2..])),
    }
}

pub(super) fn from_str(text: &str) -> Link {
    let backing = Arc::new(Backing::Memory(text.as_bytes().into()));
    let mut leaves = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = start.saturating_add(CHUNK).min(text.len());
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
    build(&leaves)
}

/// All arguments are valid offsets relative to this subtree. Existing leaves
/// are always valid UTF-8, and splitting never divides a code point.
pub(super) fn split(node: Link, offset: u64) -> Result<(Link, Link)> {
    let Some(node) = node else {
        debug_assert_eq!(offset, 0);
        return Ok((None, None));
    };
    if offset == 0 {
        return Ok((None, Some(node)));
    }
    if offset == node.bytes {
        return Ok((Some(node), None));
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
        Kind::Leaf(p) => p.backing.with_bytes(p.start, node.bytes as usize, |bytes| {
            let index = offset as usize;
            if !std::str::from_utf8(bytes)?.is_char_boundary(index) {
                return Err(TextError::InvalidBoundary(ByteOffset::new(offset)));
            }
            Ok((
                Some(leaf(p.backing.clone(), p.start, &bytes[..index])),
                Some(leaf(p.backing.clone(), p.start + offset, &bytes[index..])),
            ))
        }),
    }
}

/// Boundary detection needs only the target byte; continuation bytes are
/// the only invalid offsets in an already valid UTF-8 sequence.
pub(super) fn is_boundary(node: &Node, offset: u64) -> Result<bool> {
    if offset == 0 || offset == node.bytes {
        return Ok(true);
    }
    match &node.kind {
        Kind::Branch(a, _b) if offset < a.bytes => is_boundary(a, offset),
        Kind::Branch(a, b) => is_boundary(b, offset - a.bytes),
        Kind::Leaf(p) => p.backing.with_bytes(p.start + offset, 1, |bytes| {
            Ok(bytes[0] & 0b1100_0000 != 0b1000_0000)
        }),
    }
}

pub(super) fn nth_lf(node: &Node, n: u64) -> Result<u64> {
    match &node.kind {
        Kind::Branch(a, _) if n < a.lf => nth_lf(a, n),
        Kind::Branch(a, b) => Ok(a.bytes + nth_lf(b, n - a.lf)?),
        Kind::Leaf(p) => p.backing.with_bytes(p.start, node.bytes as usize, |bytes| {
            let mut remaining = n;
            for (i, &byte) in bytes.iter().enumerate() {
                if byte == b'\n' {
                    if remaining == 0 {
                        return Ok(i as u64);
                    }
                    remaining -= 1;
                }
            }
            unreachable!("cached LF count guarantees the requested LF exists")
        }),
    }
}

/// Number of LF bytes strictly before an offset.
pub(super) fn preceding_lf(node: &Node, offset: u64) -> Result<u64> {
    if offset == 0 {
        return Ok(0);
    }
    if offset == node.bytes {
        return Ok(node.lf);
    }
    match &node.kind {
        Kind::Branch(a, _) if offset < a.bytes => preceding_lf(a, offset),
        Kind::Branch(a, b) => Ok(a.lf + preceding_lf(b, offset - a.bytes)?),
        Kind::Leaf(p) => p
            .backing
            .with_bytes(p.start, offset as usize, |bytes| Ok(count_lf(bytes))),
    }
}

pub(super) fn visit(
    node: &Node,
    range: Range<u64>,
    visitor: &mut impl FnMut(&str) -> Result<()>,
) -> Result<()> {
    if range.is_empty() {
        return Ok(());
    }
    match &node.kind {
        Kind::Branch(a, b) => {
            if range.start < a.bytes {
                visit(a, range.start..range.end.min(a.bytes), visitor)?;
            }
            if range.end > a.bytes {
                visit(
                    b,
                    range.start.saturating_sub(a.bytes)..range.end - a.bytes,
                    visitor,
                )?;
            }
            Ok(())
        }
        Kind::Leaf(p) => p.backing.with_bytes(
            p.start + range.start,
            (range.end - range.start) as usize,
            |bytes| visitor(std::str::from_utf8(bytes)?),
        ),
    }
}

#[cfg(test)]
pub(super) fn assert_invariants(node: &Node) {
    match &node.kind {
        Kind::Leaf(p) => {
            assert!(node.bytes > 0 && node.bytes <= CHUNK as u64 + 3);
            p.backing
                .with_bytes(p.start, node.bytes as usize, |bytes| {
                    assert!(std::str::from_utf8(bytes).is_ok());
                    assert_eq!(node.lf, count_lf(bytes));
                    Ok(())
                })
                .unwrap();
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
