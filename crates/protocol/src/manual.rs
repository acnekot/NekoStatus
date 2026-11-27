//! Manual overrides (`POST /api/v1/override`): the highest-priority input.

use serde::{Deserialize, Serialize};

use crate::UnixMillis;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverrideMode {
    /// No override; let inference decide.
    #[default]
    Auto,
    /// 一键隐身: the public sees "offline"; friends still see the real state.
    Stealth,
    /// 专注勿扰: shown as DND, pokes disabled.
    Focus,
    /// 自定义文案.
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualOverride {
    pub mode: OverrideMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    /// Auto-revert time; `None` = until cleared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<UnixMillis>,
    pub set_at: UnixMillis,
}

impl ManualOverride {
    pub fn new(mode: OverrideMode, set_at: UnixMillis) -> Self {
        Self {
            mode,
            text: None,
            emoji: None,
            expires_at: None,
            set_at,
        }
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn expiring_at(mut self, at: UnixMillis) -> Self {
        self.expires_at = Some(at);
        self
    }

    /// Non-`Auto` and not yet expired.
    pub fn is_active(&self, now: UnixMillis) -> bool {
        self.mode != OverrideMode::Auto && self.expires_at.is_none_or(|e| now < e)
    }
}
