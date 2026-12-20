//! Frontend-independent selection of ordered list entries.
#[derive(Default)]
pub struct ListSelection {
    selected: std::collections::BTreeSet<usize>,
    anchor: Option<usize>,
}
impl ListSelection {
    pub fn contains(&self, index: usize) -> bool { self.selected.contains(&index) }
    pub fn indices(&self) -> impl Iterator<Item = usize> + '_ { self.selected.iter().copied() }
    pub fn choose(&mut self, index: usize, toggle: bool, extend: bool) {
        if extend {
            let anchor = *self.anchor.get_or_insert(index);
            self.selected = (anchor.min(index)..=anchor.max(index)).collect();
        } else {
            self.anchor = Some(index);
            if toggle {
                if !self.selected.remove(&index) { self.selected.insert(index); }
            } else {
                self.selected.clear();
                self.selected.insert(index);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toggle_and_range() {
        let mut s = ListSelection::default();
        s.choose(2, false, false);
        s.choose(4, true, false);
        assert_eq!(s.indices().collect::<Vec<_>>(), vec![2,4]);
        s.choose(2, true, false);
        assert_eq!(s.indices().collect::<Vec<_>>(), vec![4]);
        s.choose(5, false, true);
        assert_eq!(s.indices().collect::<Vec<_>>(), vec![2,3,4,5]);
        s.choose(3, false, true);
        assert_eq!(s.indices().collect::<Vec<_>>(), vec![2,3]);
    }
}
