//! TOML schema for privacy rules. See `config/privacy.example.toml`.

use nekostatus_protocol::AppCategory;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PrivacyConfig {
    /// 严格隐私: never report any window title, even for allow-listed apps.
    pub strict: bool,
    /// Built-in sensitive list (password managers, banks, chat apps,
    /// incognito windows): their titles are never reported.
    pub use_builtin_rules: bool,
    /// Titles longer than this are cut.
    pub max_title_len: usize,
    /// Replace e-mail addresses inside titles with `[email]`.
    pub redact_emails: bool,
    /// Apps whose titles may be reported. Anything not listed: app name only.
    pub allow: Vec<AllowRule>,
    /// User blacklist: matching apps/windows become "处理私事中".
    pub deny: Vec<DenyRule>,
    pub network: NetworkConfig,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            strict: false,
            use_builtin_rules: true,
            max_title_len: 80,
            redact_emails: true,
            allow: Vec::new(),
            deny: Vec::new(),
            network: NetworkConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllowRule {
    /// Wildcard matched (case-insensitively) against app id **or** app name.
    pub app: String,
    /// Report the window title for this app.
    #[serde(default = "yes")]
    pub title: bool,
    /// Optional category hint forwarded to inference.
    #[serde(default)]
    pub category: Option<AppCategory>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DenyRule {
    /// Wildcard matched against app id or name.
    #[serde(default)]
    pub app: Option<String>,
    /// Regex matched against the raw window title. When both `app` and
    /// `title` are given, both must match.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub reason: PrivateReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivateReason {
    PasswordManager,
    Finance,
    Chat,
    Incognito,
    #[default]
    Custom,
}

/// SSID → zone mapping. Evaluated on-device only; SSIDs are never sent.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkConfig {
    pub home: Vec<String>,
    pub work: Vec<String>,
}
