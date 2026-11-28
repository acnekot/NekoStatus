//! On-device redaction engine ("防社死").
//!
//! Policy, in order:
//! 1. **Sensitive apps** (built-in list: password managers, banking, chat
//!    apps, incognito windows): the app name is shown, the title never is —
//!    not even when the app is allow-listed.
//! 2. **User blacklist** (`[[deny]]`): the whole foreground app is replaced
//!    by [`ForegroundApp::private_placeholder`] ("处理私事中").
//! 3. **Default deny for titles**: only apps on the `[[allow]]` list may send
//!    their window title, and never in strict mode.
//! 4. Titles that pass are trimmed, e-mail-redacted and length-capped.
//!
//! Wi-Fi SSIDs are mapped to `home / work / away` here and never leave the
//! device.

mod builtin;
pub mod config;

pub use config::{AllowRule, DenyRule, NetworkConfig, PrivacyConfig, PrivateReason};

use nekostatus_protocol::text::{truncate_chars, wildcard_match};
use nekostatus_protocol::{AppCategory, ForegroundApp, MAX_NAME_LEN, NetworkZone};
use regex::Regex;
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum PrivacyError {
    #[error("invalid privacy TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("invalid title regex {pattern:?}: {source}")]
    Regex {
        pattern: String,
        #[source]
        source: regex::Error,
    },
    #[error("deny rule #{0} has neither `app` nor `title`")]
    EmptyDenyRule(usize),
}

/// Foreground info as captured by a collector, before any redaction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawForeground {
    pub app_id: String,
    pub app_name: String,
    pub title: Option<String>,
    /// Collector-level hint (e.g. browser reports a private window).
    pub incognito: bool,
    /// Collector-level category guess (e.g. exe under `steamapps` ⇒ game).
    /// An allow rule's `category` takes precedence.
    pub category_hint: Option<AppCategory>,
}

impl RawForeground {
    pub fn new(app_id: impl Into<String>, app_name: impl Into<String>) -> Self {
        Self {
            app_id: app_id.into(),
            app_name: app_name.into(),
            ..Default::default()
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
}

/// What happened to a foreground app (for the desktop "访客看到的样子" preview).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "decision", content = "reason", rename_all = "snake_case")]
pub enum Decision {
    /// Allow-listed: title reported.
    TitleAllowed,
    /// Default: app name only.
    AppOnly,
    /// Built-in sensitive app/window: app name only, title always dropped.
    Sensitive(PrivateReason),
    /// User blacklist: replaced by the private placeholder.
    Private(PrivateReason),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sanitized {
    pub app: ForegroundApp,
    pub decision: Decision,
}

#[derive(Debug)]
struct CompiledDeny {
    app: Option<String>,
    title: Option<Regex>,
    reason: PrivateReason,
    /// Built-in rules only hide the title; user rules hide the whole app.
    builtin: bool,
}

impl CompiledDeny {
    fn matches(&self, raw: &RawForeground) -> bool {
        let app_ok = self
            .app
            .as_deref()
            .is_none_or(|p| app_matches(p, &raw.app_id, &raw.app_name));
        let title_ok = match &self.title {
            None => true,
            Some(re) => raw.title.as_deref().is_some_and(|t| re.is_match(t)),
        };
        app_ok && title_ok
    }
}

fn app_matches(pattern: &str, app_id: &str, app_name: &str) -> bool {
    wildcard_match(pattern, app_id) || wildcard_match(pattern, app_name)
}

fn compile_regex(pattern: &str) -> Result<Regex, PrivacyError> {
    Regex::new(pattern).map_err(|source| PrivacyError::Regex {
        pattern: pattern.to_owned(),
        source,
    })
}

#[derive(Debug)]
pub struct PrivacyEngine {
    strict: bool,
    max_title_len: usize,
    redact_emails: bool,
    allow: Vec<AllowRule>,
    deny: Vec<CompiledDeny>,
    network: NetworkConfig,
    email_re: Regex,
}

impl Default for PrivacyEngine {
    fn default() -> Self {
        Self::new(PrivacyConfig::default()).expect("built-in rules are valid")
    }
}

impl PrivacyEngine {
    pub fn new(cfg: PrivacyConfig) -> Result<Self, PrivacyError> {
        let mut deny = Vec::new();
        if cfg.use_builtin_rules {
            for (app, reason) in builtin::DENY_APPS {
                deny.push(CompiledDeny {
                    app: Some((*app).to_owned()),
                    title: None,
                    reason: *reason,
                    builtin: true,
                });
            }
            for (title, reason) in builtin::DENY_TITLES {
                deny.push(CompiledDeny {
                    app: None,
                    title: Some(compile_regex(title)?),
                    reason: *reason,
                    builtin: true,
                });
            }
        }
        for (i, rule) in cfg.deny.iter().enumerate() {
            if rule.app.is_none() && rule.title.is_none() {
                return Err(PrivacyError::EmptyDenyRule(i));
            }
            deny.push(CompiledDeny {
                app: rule.app.clone(),
                title: rule.title.as_deref().map(compile_regex).transpose()?,
                reason: rule.reason,
                builtin: false,
            });
        }
        Ok(Self {
            strict: cfg.strict,
            max_title_len: cfg.max_title_len,
            redact_emails: cfg.redact_emails,
            allow: cfg.allow,
            deny,
            network: cfg.network,
            email_re: compile_regex(r"(?i)[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}")?,
        })
    }

    pub fn from_toml(src: &str) -> Result<Self, PrivacyError> {
        Self::new(toml::from_str::<PrivacyConfig>(src)?)
    }

    pub fn is_strict(&self) -> bool {
        self.strict
    }

    /// Toggled live from the desktop "严格隐私" switch.
    pub fn set_strict(&mut self, strict: bool) {
        self.strict = strict;
    }

    /// Redact one foreground app.
    pub fn sanitize_foreground(&self, raw: &RawForeground) -> Sanitized {
        if let Some(rule) = self.deny.iter().find(|r| !r.builtin && r.matches(raw)) {
            return private(rule.reason);
        }
        let sensitive = if raw.incognito {
            Some(PrivateReason::Incognito)
        } else {
            self.deny
                .iter()
                .find(|r| r.builtin && r.matches(raw))
                .map(|r| r.reason)
        };

        let rule = self
            .allow
            .iter()
            .find(|r| app_matches(&r.app, &raw.app_id, &raw.app_name));

        let mut app = ForegroundApp::new(raw.app_id.trim(), raw.app_name.trim());
        truncate_chars(&mut app.app_id, MAX_NAME_LEN);
        truncate_chars(&mut app.app_name, MAX_NAME_LEN);
        if app.app_name.is_empty() {
            app.app_name = app.app_id.clone();
        }
        app.category = rule.and_then(|r| r.category).or(raw.category_hint);

        let title = match rule {
            Some(r) if r.title && !self.strict && sensitive.is_none() => {
                raw.title.as_deref().and_then(|t| self.clean_title(t))
            }
            _ => None,
        };
        let decision = if let Some(reason) = sensitive {
            Decision::Sensitive(reason)
        } else if title.is_some() {
            Decision::TitleAllowed
        } else {
            Decision::AppOnly
        };
        app.title = title;
        Sanitized { app, decision }
    }

    fn clean_title(&self, title: &str) -> Option<String> {
        let mut t = if self.redact_emails {
            self.email_re.replace_all(title, "[email]").into_owned()
        } else {
            title.to_owned()
        };
        t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.is_empty() {
            return None;
        }
        if t.chars().count() > self.max_title_len {
            truncate_chars(&mut t, self.max_title_len.saturating_sub(1));
            t.push('…');
        }
        Some(t)
    }

    /// Map the current Wi-Fi SSID (None = no Wi-Fi / cellular) to a zone.
    pub fn map_network(&self, ssid: Option<&str>) -> NetworkZone {
        let Some(ssid) = ssid.map(str::trim).filter(|s| !s.is_empty()) else {
            return NetworkZone::Away;
        };
        let hit = |list: &[String]| list.iter().any(|p| wildcard_match(p, ssid));
        if hit(&self.network.home) {
            NetworkZone::Home
        } else if hit(&self.network.work) {
            NetworkZone::Work
        } else {
            NetworkZone::Away
        }
    }
}

fn private(reason: PrivateReason) -> Sanitized {
    Sanitized {
        app: ForegroundApp::private_placeholder(),
        decision: Decision::Private(reason),
    }
}
