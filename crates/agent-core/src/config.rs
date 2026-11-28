//! Agent configuration (`agent.toml`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use nekostatus_privacy::PrivacyConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentConfig {
    /// Server base URL, e.g. `https://status.example.com`.
    pub server: String,
    /// Device token from `nekostatus device add`.
    pub token: String,
    /// Display name; defaults to the host name.
    pub device_name: Option<String>,
    /// Quiet period after a window/app switch before reporting. (0.8 s, capped at 1.5 s)
    pub debounce_ms: u64,
    /// Heartbeat interval when nothing changes. (45 s; must stay < 90 s)
    pub keepalive_secs: u64,
    /// Override the local control socket / pipe path.
    pub control_socket: Option<String>,
    /// Friendly names for app ids (mainly Android package names).
    pub app_labels: HashMap<String, String>,
    /// Also report the list of open apps (taskbar windows / recent tasks).
    pub report_open_apps: bool,
    /// On-device privacy rules (same schema as `privacy.example.toml`).
    pub privacy: PrivacyConfig,
    pub discord: DiscordRpcConfig,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            server: String::new(),
            token: String::new(),
            device_name: None,
            debounce_ms: 800,
            keepalive_secs: 45,
            control_socket: None,
            app_labels: HashMap::new(),
            report_open_apps: true,
            privacy: PrivacyConfig::default(),
            discord: DiscordRpcConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DiscordRpcConfig {
    /// Show the (public) status as Discord Rich Presence via local IPC.
    pub enabled: bool,
    /// Application ID from the Discord developer portal.
    pub client_id: String,
    /// Mirror the phone's state when the phone is the primary device.
    pub mirror_mobile: bool,
    /// Optional uploaded art asset key for the large image.
    pub large_image: Option<String>,
}

impl Default for DiscordRpcConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            client_id: String::new(),
            mirror_mobile: true,
            large_image: None,
        }
    }
}

impl AgentConfig {
    pub fn parse(src: &str) -> anyhow::Result<Self> {
        let mut cfg: AgentConfig = toml::from_str(src)?;
        cfg.server = cfg.server.trim().trim_end_matches('/').to_owned();
        cfg.token = cfg.token.trim().to_owned();
        cfg.keepalive_secs = cfg.keepalive_secs.clamp(10, 80);
        // Old configs shipped 2500; anything above 1.5 s only makes the page lag.
        cfg.debounce_ms = cfg.debounce_ms.min(1_500);
        Ok(cfg)
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let src =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&src).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        if !(self.server.starts_with("http://") || self.server.starts_with("https://")) {
            bail!("`server` must be an http(s) URL");
        }
        if self.token.is_empty() {
            bail!("`token` is empty — create one with `nekostatus device add <id>` on the server");
        }
        if self.discord.enabled && self.discord.client_id.trim().is_empty() {
            bail!("discord.enabled needs discord.client_id");
        }
        Ok(())
    }
}

/// Default locations per platform.
pub mod paths {
    use super::*;

    #[cfg(target_os = "android")]
    pub fn data_dir() -> PathBuf {
        PathBuf::from("/data/adb/nekostatus")
    }

    #[cfg(windows)]
    pub fn data_dir() -> PathBuf {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("NekoStatus")
    }

    #[cfg(all(unix, not(target_os = "android")))]
    pub fn data_dir() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("nekostatus")
    }

    pub fn config_file() -> PathBuf {
        data_dir().join("agent.toml")
    }

    pub fn log_file() -> PathBuf {
        data_dir().join("agent.log")
    }

    /// Local control endpoint: a Unix socket path, or a Windows pipe name.
    pub fn control_endpoint(cfg: Option<&AgentConfig>) -> String {
        if let Some(p) = cfg.and_then(|c| c.control_socket.clone()) {
            return p;
        }
        #[cfg(windows)]
        {
            let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".into());
            format!(r"\\.\pipe\nekostatus-agent-{user}")
        }
        #[cfg(target_os = "android")]
        {
            data_dir().join("agent.sock").to_string_lossy().into_owned()
        }
        #[cfg(all(unix, not(target_os = "android")))]
        {
            match std::env::var_os("XDG_RUNTIME_DIR") {
                Some(d) => PathBuf::from(d)
                    .join("nekostatus-agent.sock")
                    .to_string_lossy()
                    .into_owned(),
                None => data_dir().join("agent.sock").to_string_lossy().into_owned(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_validate() {
        let c = AgentConfig::parse(
            r#"
            server = "https://s.example.com/ "
            token = " nekodev_x "
            keepalive_secs = 500
            [app_labels]
            "com.xingin.xhs" = "小红书"
            [privacy]
            strict = true
            [discord]
            enabled = true
            client_id = "123"
            "#,
        )
        .unwrap();
        assert_eq!(c.server, "https://s.example.com");
        assert_eq!(c.token, "nekodev_x");
        assert_eq!(
            c.keepalive_secs, 80,
            "clamped below the 90 s offline threshold"
        );
        assert!(c.privacy.strict);
        assert_eq!(c.app_labels["com.xingin.xhs"], "小红书");
        c.validate().unwrap();
        assert!(
            AgentConfig::parse("server = \"ftp://x\"\ntoken=\"t\"")
                .unwrap()
                .validate()
                .is_err()
        );
        assert!(AgentConfig::parse("bogus = 1").is_err());
    }
}
