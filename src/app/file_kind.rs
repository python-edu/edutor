//! Shared file-name classification. No content scanning or frontend dependencies.
use crate::{
    commands::IndentLanguage,
    interaction::settings::{WrapMode, WrapPolicy},
};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileKind {
    Python,
    Toml,
    Markdown,
    Text,
    Code,
    Code80,
    Code100,
    Structured120,
    Table,
    Unknown,
}

/// Line comments depend on the language, not its generic wrapping category.
pub(super) fn line_comment(path: Option<&Path>) -> Option<&'static str> {
    let Some(path) = path else { return Some("#"); }; // untitled / tutorial
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
    if matches!(name.as_str(), "makefile" | "gnumakefile" | "dockerfile" | "containerfile") {
        return Some("#");
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    Some(match ext.as_str() {
        "txt" | "text" | "py" | "pyi" | "pyw" | "toml" | "yaml" | "yml" | "sh" |
        "bash" | "zsh" | "fish" | "ps1" | "rb" | "r" | "jl" => "#",
        "rs" | "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "java" | "js" |
        "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "cs" | "kt" | "kts" | "scala" |
        "go" | "swift" | "php" | "scss" => "//",
        "sql" | "lua" => "--",
        "ini" => ";",
        "tex" => "%",
        // JSON, HTML, CSS and unknown formats have no assumed line marker.
        _ => return None,
    })
}

impl FileKind {
    pub fn detect(path: Option<&Path>) -> Self {
        let Some(path) = path else { return Self::Unknown; };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
        match name.as_str() {
            "readme" | "license" | "licence" | "changelog" | "notice" | "authors" => return Self::Text,
            "makefile" | "gnumakefile" | "dockerfile" | "containerfile" => return Self::Code,
            _ => {}
        }
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        match extension.as_str() {
            "py" | "pyi" | "pyw" => Self::Python,
            "toml" => Self::Toml,
            "md" | "markdown" | "mdown" | "mkd" => Self::Markdown,
            "txt" | "text" | "rst" | "adoc" | "asciidoc" => Self::Text,
            "csv" | "tsv" | "psv" => Self::Table,
            "rs" | "java" => Self::Code100,
            "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" |
            "html" | "htm" | "css" | "scss" => Self::Code80,
            "json" | "jsonl" | "yaml" | "yml" => Self::Structured120,
            "cs" | "kt" | "kts" | "scala" |
            "xml" | "ini" | "conf" | "sh" | "bash" | "zsh" | "fish" | "ps1" |
            "rb" | "go" | "lua" | "php" | "swift" | "sql" | "r" | "jl" | "ipynb" |
            "tex" | "log" => Self::Code,
            _ => Self::Unknown,
        }
    }

    pub fn ruler(self) -> u16 {
        match self {
            Self::Python => 79,
            Self::Code80 => 80,
            Self::Code100 => 100,
            Self::Toml | Self::Markdown | Self::Text | Self::Structured120 => 120,
            _ => 0,
        }
    }

    pub fn indentation(self) -> IndentLanguage {
        match self {
            Self::Python => IndentLanguage::Python,
            Self::Toml => IndentLanguage::Toml,
            _ => IndentLanguage::Plain,
        }
    }

    pub fn wrap(self, policy: WrapPolicy, manual_width: u16) -> (WrapMode, u16) {
        if let Some(mode) = policy.manual_mode() {
            return (mode, manual_width);
        }
        match self {
            Self::Markdown | Self::Text => (WrapMode::Word, 120),
            // Preserve columns and logical lines in source, data and unknown formats.
            _ => (WrapMode::Off, 0),
        }
    }
}

#[cfg(test)]
#[test]
fn comment_markers_follow_file_extensions_not_wrap_categories() {
    assert_eq!(line_comment(None), Some("#"));
    assert_eq!(line_comment(Some(Path::new("test.py"))), Some("#"));
    assert_eq!(line_comment(Some(Path::new("test.RS"))), Some("//"));
    assert_eq!(line_comment(Some(Path::new("query.sql"))), Some("--"));
    assert_eq!(line_comment(Some(Path::new("test.json"))), None);
    assert_eq!(line_comment(Some(Path::new("page.html"))), None);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_kind_uses_case_insensitive_extensions_and_known_names() {
        for (name, expected) in [
            ("code.PY", FileKind::Python), ("Cargo.toml", FileKind::Toml),
            ("guide.MD", FileKind::Markdown), ("README", FileKind::Text),
            ("notes.txt", FileKind::Text), ("table.CSV", FileKind::Table),
            ("script.rs", FileKind::Code100), ("Dockerfile", FileKind::Code),
            ("data.json", FileKind::Structured120), ("flight.unknown", FileKind::Unknown),
        ] {
            assert_eq!(FileKind::detect(Some(Path::new(name))), expected);
        }
        assert_eq!(FileKind::detect(None), FileKind::Unknown);
        assert!(matches!(FileKind::Python.indentation(), IndentLanguage::Python));
        assert!(matches!(FileKind::Toml.indentation(), IndentLanguage::Toml));
    }
    #[test]
    fn auto_ruler_is_independent_of_wrap_and_unknown_formats_have_none() {
        for (name, width) in [("a.py", 79), ("a.rs", 100), ("a.cpp", 80),
            ("a.java", 100), ("a.ts", 80), ("a.css", 80), ("a.toml", 120),
            ("a.yaml", 120), ("a.json", 120), ("a.md", 120), ("a.txt", 120),
            ("a.csv", 0), ("a.tsv", 0), ("a.unknown", 0)] {
            assert_eq!(FileKind::detect(Some(Path::new(name))).ruler(), width);
        }
    }
    #[test]
    fn automatic_wrap_is_per_file_and_manual_values_override_it() {
        for kind in [FileKind::Python, FileKind::Toml, FileKind::Code, FileKind::Table, FileKind::Unknown] {
            assert_eq!(kind.wrap(WrapPolicy::Auto, 79), (WrapMode::Off, 0));
        }
        for kind in [FileKind::Text, FileKind::Markdown] {
            assert_eq!(kind.wrap(WrapPolicy::Auto, 79), (WrapMode::Word, 120));
        }
        for kind in [FileKind::Python, FileKind::Markdown, FileKind::Table] {
            assert_eq!(kind.wrap(WrapPolicy::Char, 79), (WrapMode::Char, 79));
            assert_eq!(kind.wrap(WrapPolicy::Off, 79), (WrapMode::Off, 79));
        }
    }
}
