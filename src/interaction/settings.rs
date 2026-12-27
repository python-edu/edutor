//! Typed live settings and their TOML representation, shared by every host.
//! The editor owns live values; the picker receives a read-only snapshot.
use super::Profile;
use crate::presentation::theme::ThemeName;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapMode {
    #[default]
    Off,
    Word,
    Char,
}

/// A persisted choice, distinct from the resolved visual layout policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapPolicy {
    #[default]
    Auto,
    Off,
    Word,
    Char,
}
impl WrapPolicy {
    pub fn manual_mode(self) -> Option<WrapMode> {
        match self {
            Self::Auto => None,
            Self::Off => Some(WrapMode::Off),
            Self::Word => Some(WrapMode::Word),
            Self::Char => Some(WrapMode::Char),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Numbers {
    #[default]
    Relative,
    Absolute,
    Off,
}
impl Numbers {
    fn name(self) -> &'static str {
        match self {
            Self::Relative => "relative",
            Self::Absolute => "absolute",
            Self::Off => "off",
        }
    }

    /// The primary cursor's row always has its actual one-based number.
    pub fn label(self, line: u64, current: u64) -> Option<u64> {
        match self {
            Self::Off => None,
            Self::Relative if line != current => Some(line.abs_diff(current)),
            _ => Some(line.saturating_add(1)),
        }
    }
}

/// Independent visual length guide; zero disables a fixed guide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ruler {
    #[default]
    Auto,
    Column(u16),
}
impl Ruler {
    pub fn resolve(self, automatic: u16) -> Option<usize> {
        let width = match self { Self::Auto => automatic, Self::Column(n) => n };
        (width != 0).then_some(usize::from(width))
    }
}

/// Automatic vertical caret placement in visible (possibly wrapped) rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollOff {
    Margin(u16),
    Center,
    LowerThird,
}
impl Default for ScrollOff {
    fn default() -> Self { Self::LowerThird }
}
impl ScrollOff {
    pub fn margin(self, rows: usize) -> usize {
        match self { Self::Margin(n) => usize::from(n).min(rows.saturating_sub(1) / 2), _ => 0 }
    }
    pub fn fixed_row(self, rows: usize) -> Option<usize> {
        let last = rows.saturating_sub(1);
        match self {
            Self::Margin(_) => None,
            Self::Center => Some(last / 2),
            Self::LowerThird => Some(last - last / 3),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Theme,
    Ruler,
    Hints,
    Profile,
    Numbers,
    Wrap,
    WrapWidth,
    ScrollOff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Theme(ThemeName),
    Ruler(Ruler),
    Hints(bool),
    Profile(Profile),
    Numbers(Numbers),
    Wrap(WrapPolicy),
    WrapWidth(u16),
    ScrollOff(ScrollOff),
}

impl Change {
    pub fn setting(self) -> Setting {
        match self {
            Self::Theme(_) => Setting::Theme,
            Self::Ruler(_) => Setting::Ruler,
            Self::Hints(_) => Setting::Hints,
            Self::Profile(_) => Setting::Profile,
            Self::Numbers(_) => Setting::Numbers,
            Self::Wrap(_) => Setting::Wrap,
            Self::WrapWidth(_) => Setting::WrapWidth,
            Self::ScrollOff(_) => Setting::ScrollOff,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub hints: bool,
    pub profile: Profile,
    pub numbers: Numbers,
    pub wrap: WrapPolicy,
    /// Zero means use the visible content width.
    pub wrap_width: u16,
    pub ruler: Ruler,
    pub theme: ThemeName,
    pub scrolloff: ScrollOff,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self { hints: true, profile: Profile::Classic, numbers: Numbers::Relative, wrap: WrapPolicy::Auto, wrap_width: 0, ruler: Ruler::Auto, theme: ThemeName::EduDark, scrolloff: ScrollOff::default() }
    }
}

impl Snapshot {
    pub fn parse(source: &str) -> Result<Self, String> {
        let table: toml::Table = source.parse::<toml::Table>().map_err(|e| e.to_string())?;
        let mut settings = Self::default();
        for (group, entries) in table {
            if !Setting::ALL.iter().any(|s| s.field().0 == group.as_str()) {
                return Err(format!("Unknown settings group: {group}"));
            }
            let entries = entries.as_table().ok_or_else(|| format!("{group}: expected a table"))?;
            for (key, value) in entries {
                let setting = Setting::ALL.into_iter()
                    .find(|s| s.field() == (group.as_str(), key.as_str()))
                    .ok_or_else(|| format!("Unknown setting: {group}.{key}"))?;
                let raw = if setting == Setting::Hints {
                    value.as_bool().map(|b| if b { "on" } else { "off" })
                } else {
                    value.as_str()
                };
                let change = (if setting == Setting::WrapWidth {
                    value.as_integer().and_then(|n| u16::try_from(n).ok()).filter(|n| *n <= 10000).map(Change::WrapWidth)
                } else if setting == Setting::ScrollOff {
                    if let Some(n) = value.as_integer() {
                        u16::try_from(n).ok().filter(|n| *n <= 10000).map(|n| Change::ScrollOff(ScrollOff::Margin(n)))
                    } else { raw.filter(|v| matches!(*v, "center" | "lower-third")).and_then(|v| setting.parse(v)) }
                } else if setting == Setting::Ruler {
                    if let Some(n) = value.as_integer() {
                        u16::try_from(n).ok().filter(|n| *n <= 10000).map(|n| Change::Ruler(Ruler::Column(n)))
                    } else { raw.filter(|v| matches!(*v, "auto" | "off")).and_then(|v| setting.parse(v)) }
                } else { raw.and_then(|v| setting.parse(v)) })
                    .ok_or_else(|| format!("{group}.{key}: expected {}", setting.config_choices()))?;
                settings.apply(change);
            }
        }
        Ok(settings)
    }

    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Theme(value) => self.theme = value,
            Change::Ruler(value) => self.ruler = value,
            Change::Hints(value) => self.hints = value,
            Change::Profile(value) => self.profile = value,
            Change::Numbers(value) => self.numbers = value,
            Change::Wrap(value) => self.wrap = value,
            Change::WrapWidth(value) => self.wrap_width = value,
            Change::ScrollOff(value) => self.scrolloff = value,
        }
    }

    /// Only actual supported settings are documented here. The running
    /// defaults, allowed values and descriptions come from the same types.
    pub fn template() -> String {
        let defaults = Self::default();
        let mut text = "# Edutor configuration. Uncomment a setting to override its default.\n\n".to_owned();
        for group in ["editor", "hints"] {
            text.push_str(&format!("[{group}]\n\n"));
            for setting in Setting::ALL.into_iter().filter(|s| s.field().0 == group) {
                let (_, key) = setting.field();
                let default = setting.toml_literal(defaults);
                text.push_str(&setting.annotation());
                text.push_str(&format!("# {key} = {default}\n\n"));
            }
        }
        text
    }
}

impl Setting {
    pub const ALL: [Self; 8] = [Self::Hints, Self::Profile, Self::Numbers, Self::Wrap, Self::WrapWidth, Self::Ruler, Self::Theme, Self::ScrollOff];

    pub fn name(self) -> &'static str {
        match self {
            Self::Hints => "hints",
            Self::Profile => "profile",
            Self::Numbers => "numbers",
            Self::Wrap => "wrap",
            Self::WrapWidth => "wrap-width",
            Self::Ruler => "ruler",
            Self::Theme => "theme",
            Self::ScrollOff => "scrolloff",
        }
    }

    pub(crate) fn field(self) -> (&'static str, &'static str) {
        match self {
            Self::Hints => ("hints", "enabled"),
            Self::WrapWidth => ("editor", "wrap_width"),
            _ => ("editor", self.name()),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Hints => "Automatic prefix hints",
            Self::Profile => "Interaction profile",
            Self::Numbers => "Line numbers",
            Self::Wrap => "Visual wrapping (auto = file type)",
            Self::WrapWidth => "Manual wrap columns (0 = window)",
            Self::Ruler => "Visual length guide (auto = file type)",
            Self::Theme => "Color theme",
            Self::ScrollOff => "Cursor screen position or scroll margin",
        }
    }

    pub fn lookup(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name().eq_ignore_ascii_case(name))
    }

    pub fn choices(self) -> &'static [&'static str] {
        match self {
            Self::Theme => ThemeName::NAMES,
            Self::Hints => &["on", "off"],
            Self::Profile => &["classic", "edusel", "vim"],
            Self::Numbers => &["relative", "absolute", "off"],
            Self::Wrap => &["auto", "off", "word", "char"],
            Self::WrapWidth => &["0", "79", "80", "100", "120"],
            Self::Ruler => &["auto", "off", "79", "80", "100", "120"],
            Self::ScrollOff => &["0", "2", "5", "10", "center", "lower-third"],
        }
    }

    pub(crate) fn annotation(self) -> String {
        format!("# {}\n# Values: {}\n# Default: {}\n",
            self.description(), self.config_choices(), self.toml_literal(Snapshot::default()))
    }

    fn config_choices(self) -> String {
        if self == Self::Hints { "true, false".into() }
        else if self == Self::WrapWidth { "integer 0..10000 (0 = window)".into() }
        else if self == Self::Ruler { "\"auto\", \"off\", integer 0..10000 (0 = off)".into() }
        else if self == Self::ScrollOff { "integer 0..10000, \"center\", \"lower-third\"".into() }
        else { self.choices().join(", ") }
    }

    pub fn current(self, snapshot: Snapshot) -> String {
        if self == Self::WrapWidth { return snapshot.wrap_width.to_string(); }
        if self == Self::ScrollOff {
            return match snapshot.scrolloff {
                ScrollOff::Margin(n) => n.to_string(),
                ScrollOff::Center => "center".into(),
                ScrollOff::LowerThird => "lower-third".into(),
            };
        }
        if self == Self::Ruler {
            return match snapshot.ruler {
                Ruler::Auto => "auto".into(),
                Ruler::Column(0) => "off".into(),
                Ruler::Column(n) => n.to_string(),
            };
        }
        match self {
            Self::Hints => if snapshot.hints { "on" } else { "off" },
            Self::Profile => match snapshot.profile {
                Profile::Classic => "classic",
                Profile::EduSel => "edusel",
                Profile::Vim => "vim",
            },
            Self::Numbers => snapshot.numbers.name(),
            Self::Theme => snapshot.theme.name(),
            Self::Wrap => match snapshot.wrap { WrapPolicy::Auto => "auto", WrapPolicy::Off => "off", WrapPolicy::Word => "word", WrapPolicy::Char => "char" },
            Self::WrapWidth | Self::Ruler | Self::ScrollOff => unreachable!(),
        }.to_owned()
    }

    pub(crate) fn toml_literal(self, snapshot: Snapshot) -> String {
        match self {
            Self::Hints => snapshot.hints.to_string(),
            Self::WrapWidth => snapshot.wrap_width.to_string(),
            Self::ScrollOff => match snapshot.scrolloff {
                ScrollOff::Margin(n) => n.to_string(),
                _ => format!("\"{}\"", self.current(snapshot)),
            },
            Self::Ruler => match snapshot.ruler {
                Ruler::Column(n) if n > 0 => n.to_string(),
                _ => format!("\"{}\"", self.current(snapshot)),
            },
            _ => format!("\"{}\"", self.current(snapshot)),
        }
    }

    pub fn parse(self, value: &str) -> Option<Change> {
        if self == Self::WrapWidth { return value.parse::<u16>().ok().filter(|n| *n <= 10000).map(Change::WrapWidth); }
        if self == Self::ScrollOff {
            return match value.to_ascii_lowercase().as_str() {
                "center" => Some(Change::ScrollOff(ScrollOff::Center)),
                "lower-third" => Some(Change::ScrollOff(ScrollOff::LowerThird)),
                _ => value.parse::<u16>().ok().filter(|n| *n <= 10000).map(|n| Change::ScrollOff(ScrollOff::Margin(n))),
            };
        }
        if self == Self::Ruler {
            return match value.to_ascii_lowercase().as_str() {
                "auto" => Some(Change::Ruler(Ruler::Auto)),
                "off" => Some(Change::Ruler(Ruler::Column(0))),
                _ => value.parse::<u16>().ok().filter(|n| *n <= 10000).map(|n| Change::Ruler(Ruler::Column(n))),
            };
        }
        match (self, value.to_ascii_lowercase().as_str()) {
            (Self::Theme, name) => ThemeName::parse(name).map(Change::Theme),
            (Self::Hints, "on") => Some(Change::Hints(true)),
            (Self::Hints, "off") => Some(Change::Hints(false)),
            (Self::Profile, "classic") => Some(Change::Profile(Profile::Classic)),
            (Self::Profile, "edusel") => Some(Change::Profile(Profile::EduSel)),
            (Self::Profile, "vim") => Some(Change::Profile(Profile::Vim)),
            (Self::Numbers, "relative") => Some(Change::Numbers(Numbers::Relative)),
            (Self::Numbers, "absolute") => Some(Change::Numbers(Numbers::Absolute)),
            (Self::Numbers, "off") => Some(Change::Numbers(Numbers::Off)),
            (Self::Wrap, "auto") => Some(Change::Wrap(WrapPolicy::Auto)),
            (Self::Wrap, "off") => Some(Change::Wrap(WrapPolicy::Off)),
            (Self::Wrap, "word") => Some(Change::Wrap(WrapPolicy::Word)),
            (Self::Wrap, "char") => Some(Change::Wrap(WrapPolicy::Char)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_displayed_setting_value_is_valid_and_current_value_roundtrips() {
        for setting in Setting::ALL {
            assert_eq!(Setting::lookup(setting.name()), Some(setting));
            for value in setting.choices() {
                let change = setting.parse(value).unwrap();
                let mut snapshot = Snapshot::default();
                snapshot.apply(change);
                assert_eq!(setting.current(snapshot), *value);
            }
            assert!(setting.parse("unknown").is_none());
        }
    }

    #[test]
    fn ruler_accepts_auto_off_and_bounded_fixed_columns() {
        assert_eq!(Ruler::Auto.resolve(79), Some(79));
        assert_eq!(Ruler::Auto.resolve(0), None);
        assert_eq!(Ruler::Column(0).resolve(79), None);
        assert_eq!(Ruler::Column(83).resolve(79), Some(83));
        for (literal, expected) in [("\"auto\"", Ruler::Auto), ("\"off\"", Ruler::Column(0)), ("0", Ruler::Column(0)), ("83", Ruler::Column(83))] {
            assert_eq!(Snapshot::parse(&format!("[editor]\nruler = {literal}")).unwrap().ruler, expected);
        }
        for literal in ["-1", "10001", "true", "3.5", "\"83\""] {
            assert!(Snapshot::parse(&format!("[editor]\nruler = {literal}")).is_err());
        }
    }

    #[test]
    fn scrolloff_accepts_numeric_margins_and_fixed_positions() {
        assert_eq!(Snapshot::default().scrolloff, ScrollOff::LowerThird);
        assert!(Snapshot::template().contains("# scrolloff = \"lower-third\""));
        for (literal, expected) in [("10", ScrollOff::Margin(10)),
            ("0", ScrollOff::Margin(0)), ("\"center\"", ScrollOff::Center),
            ("\"lower-third\"", ScrollOff::LowerThird)] {
            let snapshot = Snapshot::parse(&format!("[editor]\nscrolloff = {literal}")).unwrap();
            assert_eq!(snapshot.scrolloff, expected);
            assert_eq!(Setting::ScrollOff.toml_literal(snapshot), literal);
        }
        for invalid in ["-1", "10001", "true", "3.5", "\"10\"", "\"top\""] {
            assert!(Snapshot::parse(&format!("[editor]\nscrolloff = {invalid}")).is_err());
        }
    }

    #[test]
    fn width_accepts_custom_integers_but_not_invalid_types_or_ranges() {
        assert_eq!(Setting::WrapWidth.parse("83"), Some(Change::WrapWidth(83)));
        assert_eq!(Setting::WrapWidth.parse("0"), Some(Change::WrapWidth(0)));
        assert_eq!(Snapshot::parse("[editor]\nwrap_width = 83").unwrap().wrap_width, 83);
        for invalid in ["-1", "10001", "3.5", "auto", "\"83\""] {
            assert!(Setting::WrapWidth.parse(invalid).is_none());
            assert!(Snapshot::parse(&format!("[editor]\nwrap_width = {invalid}")).is_err());
        }
    }

    #[test]
    fn generated_toml_and_overrides_use_the_same_defaults_and_validation() {
        let template = Snapshot::template();
        assert_eq!(Snapshot::parse(&template).unwrap(), Snapshot::default());
        assert_eq!(Snapshot::default().wrap, WrapPolicy::Auto);
        assert_eq!(Snapshot::parse("[editor]\nwrap = \"char\"\nwrap_width = 79").unwrap().wrap, WrapPolicy::Char);
        let uncommented = template.replace("# profile =", "profile =")
            .replace("# numbers =", "numbers =").replace("# wrap =", "wrap =").replace("# wrap_width =", "wrap_width =").replace("# enabled =", "enabled =");
        assert_eq!(Snapshot::parse(&uncommented).unwrap(), Snapshot::default());
        assert_eq!(Snapshot::parse("[editor]\nprofile = \"edusel\"\nnumbers = \"off\"\n[hints]\nenabled = false").unwrap(),
            Snapshot { profile: Profile::EduSel, hints: false, numbers: Numbers::Off, wrap: WrapPolicy::Auto, wrap_width: 0, ruler: Ruler::Auto, theme: ThemeName::EduDark, scrolloff: ScrollOff::default() });
        assert_eq!(Snapshot::parse("[editor]\nwrap = \"word\"").unwrap().wrap, WrapPolicy::Word);
        for invalid in ["[editor]\nwrap = \"on\"", "[editor]\nnumbers = \"zero\"", "[editor]\nnumbers = 1",
            "[hints]\nenabled = \"off\"", "[editor]\nunknown = 3",
            "[future]\nfoo = true", "[editor]\nprofile = \"vim\"\nnumbers = \"bad\""] {
            assert!(Snapshot::parse(invalid).is_err(), "{invalid}");
        }
    }
}
