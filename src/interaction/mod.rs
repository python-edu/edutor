//! Reusable interaction definitions. The editing engine does not depend on
//! this module. Terminal event handling, widgets and file access stay outside.
pub mod bindings;
pub mod events;
pub mod input;
pub mod keymap;
pub mod palette;
pub mod selection;

use crate::matching::{natural_cmp, rank};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Classic,
    EduSel,
    Vim,
}
impl Profile {
    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::EduSel => "EduSel",
            Self::Vim => "Vim",
        }
    }
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn next(self) -> Self {
        match self {
            Self::Classic => Self::EduSel,
            Self::EduSel => Self::Vim,
            Self::Vim => Self::Classic,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
}
impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Insert => "INSERT",
            Self::Visual => "VISUAL",
        }
    }
}

/// An optional semantic family and order within it. Match rank always wins.
/// Otherwise group by the leading action word, then sort descriptions naturally.
pub type Family = Option<(&'static str, u8)>;

pub fn description_cmp(a: &str, af: Family, b: &str, bf: Family) -> Ordering {
    let (a_key, a_order) = af.unwrap_or((a.split_whitespace().next().unwrap_or(a), 0));
    let (b_key, b_order) = bf.unwrap_or((b.split_whitespace().next().unwrap_or(b), 0));
    natural_cmp(a_key, b_key)
        .then(a_order.cmp(&b_order))
        .then_with(|| natural_cmp(a, b))
}

/// Actual shortcuts are case-sensitive, ahead of descriptive matches.
pub fn shortcut_rank(key: &str, query: &str) -> Option<u8> {
    if query.is_empty() {
        None
    } else if key == query {
        Some(0)
    } else if key.starts_with(query) {
        Some(1)
    } else {
        None
    }
}

/// A secondary action group is an alternate way to describe the same
/// operation, not a second invocation. Prefer its wording only when its
/// match is stronger than the primary description.
pub fn descriptive_match(
    description: &'static str,
    aliases: &'static [&'static str],
    family: Family,
    query: &str,
) -> Option<(u8, &'static str, Family)> {
    let primary = rank(description, query).map(|r| (r, description, family));
    if query.is_empty() {
        return primary;
    }
    let alternate = aliases
        .iter()
        .filter_map(|&alias| {
            rank(alias, query).map(|r| {
                let group = alias.split_whitespace().next().unwrap_or(alias);
                (r, alias, family.map(|(_, order)| (group, order)))
            })
        })
        .min_by_key(|(r, _, _)| *r);
    match (primary, alternate) {
        (Some(p), Some(a)) if a.0 < p.0 => Some(a),
        (Some(p), _) => Some(p),
        (None, a) => a,
    }
}
