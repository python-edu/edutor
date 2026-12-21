//! Width-aware status line. Positions are human-readable, never byte offsets.
use super::{
    input::{Input, Mode, Profile},
    layout::fit,
    paths,
};
use std::path::Path;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(super) struct Status {
    pub text: String,
    pub mode_span: Option<(std::ops::Range<usize>, Mode)>,
    pub help_start: usize,
}

fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}
fn short_path(path: Option<&Path>, budget: usize) -> String {
    let Some(path) = path else {
        return fit("[New file]", budget);
    };
    let absolute = if let Some(home) = paths::home()
        && let Ok(rest) = path.strip_prefix(home)
    {
        if rest.as_os_str().is_empty() {
            "~".to_owned()
        } else {
            format!("~/{}", rest.display())
        }
    } else {
        path.display().to_string()
    };
    let absolute = fit(&absolute, usize::MAX);
    if width(&absolute) <= budget {
        return absolute;
    }
    // Compute a lexical relative path, including sibling directories.
    let relative = std::env::current_dir()
        .ok()
        .and_then(|cwd| {
            let a: Vec<_> = cwd.components().collect();
            let b: Vec<_> = path.components().collect();
            let shared = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
            if shared == 0 {
                return None;
            }
            let mut relative = std::path::PathBuf::new();
            for _ in shared..a.len() {
                relative.push("..");
            }
            for component in &b[shared..] {
                relative.push(component.as_os_str());
            }
            Some(fit(&relative.display().to_string(), usize::MAX))
        })
        .filter(|relative| width(relative) < width(&absolute))
        .unwrap_or(absolute);
    if width(&relative) <= budget {
        return relative;
    }
    if budget == 0 {
        return String::new();
    }
    let mut used = 1;
    let mut start = relative.len();
    for (index, g) in relative.grapheme_indices(true).rev() {
        let w = width(g);
        if used + w > budget {
            break;
        }
        used += w;
        start = index;
    }
    format!("…{}", &relative[start..])
}

pub(super) fn line(
    input: &Input,
    path: Option<&Path>,
    position: &str,
    notice: &str,
    columns: usize,
) -> Status {
    let total = columns.saturating_sub(1); // avoid terminal auto-wrap
    let margin = if total >= 30 { 2 } else { 0 };
    let help = "F1 Help";
    let help_start = total.saturating_sub(margin + help.len());
    let mut text = " ".repeat(margin);
    let mut mode_span = None;
    // Keep Help on the right, and reserve position before the path.
    let label = input.status();
    let min_left = margin
        + width(&label)
        + if notice.is_empty() {
            0
        } else {
            3 + width(notice).min(24)
        };
    let right = if !position.is_empty() && help_start >= width(position) + min_left + 4 {
        format!("{position}    ")
    } else {
        String::new()
    };
    let left_limit = help_start.saturating_sub(width(&right));
    if width(&text) + width(&label) <= left_limit {
        let start = text.len();
        text.push_str(&label);
        if input.profile != Profile::Classic {
            mode_span = Some((
                start + label.len() - input.mode.name().len()..start + label.len(),
                input.mode,
            ));
        }
    }
    // Feedback has priority over the path, but never displaces Help.
    let remaining = left_limit.saturating_sub(width(&text));
    let notice = fit(notice, remaining.saturating_sub(3));
    let reserved = if notice.is_empty() {
        0
    } else {
        width(&notice) + 3
    };
    let path_budget = remaining.saturating_sub(reserved + 3);
    if !position.is_empty() && path_budget >= 5 {
        let name = short_path(path, path_budget);
        if !name.is_empty() {
            text.push_str("   ");
            text.push_str(&name);
        }
    }
    if !notice.is_empty() {
        text.push_str("   ");
        text.push_str(&notice);
    }
    text.push_str(&" ".repeat(left_limit.saturating_sub(width(&text))));
    text.push_str(&right);
    text.push_str(help);
    text.push_str(&" ".repeat(margin));
    Status {
        text: fit(&text, total),
        mode_span,
        help_start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_keeps_help_and_position_right_aligned() {
        let mut input = Input::default();
        input.set_profile(Profile::EduSel);
        let status = line(
            &input,
            Some(Path::new("/test/long/path/document.py")),
            "Ln 3/40",
            "",
            80,
        );
        assert!(status.text.starts_with("  EduSel    NORMAL"));
        assert!(status.text.ends_with("Ln 3/40    F1 Help  "));
        assert_eq!(&status.text[status.mode_span.unwrap().0], "NORMAL");
        assert_eq!(
            width(status.text.split("F1 Help").next().unwrap()),
            status.help_start
        );
        let narrow = line(&input, None, "Ln 3/40", "Saved", 42);
        assert!(narrow.text.contains("Saved"));
        assert!(narrow.text.ends_with("F1 Help  "));
    }
}
