//! Clipboard operation identity shared by bindings, menus and app dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardOp {
    Copy,
    Cut,
    SystemReplace,
    SystemAfter,
    SystemBefore,
    InternalReplace,
    InternalAfter,
    InternalBefore,
    History,
}

impl ClipboardOp {
    pub const ALL: [Self; 9] = [
        Self::Copy,
        Self::Cut,
        Self::SystemReplace,
        Self::SystemAfter,
        Self::SystemBefore,
        Self::InternalReplace,
        Self::InternalAfter,
        Self::InternalBefore,
        Self::History,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Copy => "edit.clipboard.copy",
            Self::Cut => "edit.clipboard.cut",
            Self::SystemReplace => "edit.clipboard.system_replace",
            Self::SystemAfter => "edit.clipboard.system_after",
            Self::SystemBefore => "edit.clipboard.system_before",
            Self::InternalReplace => "edit.clipboard.internal_replace",
            Self::InternalAfter => "edit.clipboard.internal_after",
            Self::InternalBefore => "edit.clipboard.internal_before",
            Self::History => "edit.clipboard.history",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Copy => "Copy selection to both clipboards",
            Self::Cut => "Cut selection to both clipboards",
            Self::SystemReplace => "Paste system clipboard",
            Self::SystemAfter => "Paste system clipboard after selection",
            Self::SystemBefore => "Paste system clipboard before selection",
            Self::InternalReplace => "Paste internal clipboard",
            Self::InternalAfter => "Paste internal clipboard after selection",
            Self::InternalBefore => "Paste internal clipboard before selection",
            Self::History => "Clipboard history",
        }
    }
}
