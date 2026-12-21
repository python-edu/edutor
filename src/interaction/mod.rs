//! Reusable interaction definitions. The editing engine does not depend on
//! this module. Terminal event handling, widgets and file access stay outside.
pub mod bindings;
pub mod clipboard;
pub mod events;
pub mod input;
pub mod keymap;
pub mod palette;
pub mod selection;
pub mod settings;

use crate::matching::natural_cmp;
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
