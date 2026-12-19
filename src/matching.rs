//! Shared selector ordering; contiguous matches only, no fuzzy expansion.
use std::cmp::Ordering;

pub fn rank(value: &str, query: &str) -> Option<u8> {
    let value = value.to_lowercase();
    let query = query.to_lowercase();
    if query.is_empty() || value == query {
        Some(0)
    } else if value.starts_with(&query) {
        Some(1)
    } else if value.contains(&query) {
        Some(2)
    } else {
        None
    }
}

/// Compare complete digit runs without integer conversion or overflow.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let a = a.to_lowercase();
    let b = b.to_lowercase();
    let (mut a, mut b) = (a.as_str(), b.as_str());
    let mut tie = Ordering::Equal;
    while let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) {
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let na = a.bytes().take_while(u8::is_ascii_digit).count();
            let nb = b.bytes().take_while(u8::is_ascii_digit).count();
            let va = a[..na].trim_start_matches('0');
            let vb = b[..nb].trim_start_matches('0');
            let order = va.len().cmp(&vb.len()).then_with(|| va.cmp(vb));
            if order != Ordering::Equal {
                return order;
            }
            tie = tie.then(na.cmp(&nb));
            (a, b) = (&a[na..], &b[nb..]);
        } else {
            let order = x.cmp(&y);
            if order != Ordering::Equal {
                return order;
            }
            (a, b) = (&a[x.len_utf8()..], &b[y.len_utf8()..]);
        }
    }
    a.len().cmp(&b.len()).then(tie)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contiguous_rank_and_numeric_order() {
        assert_eq!(rank("Abc", "abc"), Some(0));
        assert_eq!(rank("Abcd", "ABC"), Some(1));
        assert_eq!(rank("zabc", "ABC"), Some(2));
        assert_eq!(rank("a-b-c", "abc"), None);
        let mut names = ["x10", "x02", "x01", "x1", "x2"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["x1", "x01", "x2", "x02", "x10"]);
        assert_eq!(
            natural_cmp("x999999999999999999999", "x1000000000000000000000"),
            Ordering::Less
        );
    }
}
