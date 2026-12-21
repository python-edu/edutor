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
    Table,
    Unknown,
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
            "rs" | "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "cs" | "java" |
            "kt" | "kts" | "scala" | "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" |
            "html" | "htm" | "css" | "scss" | "json" | "jsonl" | "yaml" | "yml" |
            "xml" | "ini" | "conf" | "sh" | "bash" | "zsh" | "fish" | "ps1" |
            "rb" | "go" | "lua" | "php" | "swift" | "sql" | "r" | "jl" | "ipynb" |
            "tex" | "log" => Self::Code,
            _ => Self::Unknown,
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
mod tests {
    use super::*;
    #[test]
    fn file_kind_uses_case_insensitive_extensions_and_known_names() {
        for (name, expected) in [
            ("code.PY", FileKind::Python), ("Cargo.toml", FileKind::Toml),
            ("guide.MD", FileKind::Markdown), ("README", FileKind::Text),
            ("notes.txt", FileKind::Text), ("table.CSV", FileKind::Table),
            ("script.rs", FileKind::Code), ("Dockerfile", FileKind::Code),
            ("data.json", FileKind::Code), ("flight.unknown", FileKind::Unknown),
        ] {
            assert_eq!(FileKind::detect(Some(Path::new(name))), expected);
        }
        assert_eq!(FileKind::detect(None), FileKind::Unknown);
        assert!(matches!(FileKind::Python.indentation(), IndentLanguage::Python));
        assert!(matches!(FileKind::Toml.indentation(), IndentLanguage::Toml));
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
