use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::Context;
use nekostatus_inference::InferenceConfig;
use nekostatus_protocol::ProfileLink;
use serde::Deserialize;

use crate::auth::sha256_hex;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub listen: SocketAddr,
    /// SQLite file path, or `:memory:`.
    pub database: PathBuf,
    /// Admin token (plain) — or use `admin_token_sha256`.
    pub admin_token: Option<String>,
    pub admin_token_sha256: Option<String>,
    /// Share these as `?key=…` to give friends the detailed view.
    pub friend_keys: Vec<String>,
    /// Honour `X-Forwarded-For` / `X-Real-IP` (only behind a reverse proxy!).
    pub trust_proxy: bool,
    /// Allowed CORS origins (empty = same-origin only; `"*"` = any).
    pub cors_origins: Vec<String>,
    /// Seconds between periodic re-evaluations.
    pub tick_secs: u64,
    pub profile: ProfileConfig,
    pub poke: PokeConfig,
    pub inference: InferenceConfig,
    pub discord: DiscordConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: "0.0.0.0:8787".parse().expect("valid"),
            database: PathBuf::from("nekostatus.db"),
            admin_token: None,
            admin_token_sha256: None,
            friend_keys: Vec::new(),
            trust_proxy: false,
            cors_origins: Vec::new(),
            tick_secs: 1,
            profile: ProfileConfig::default(),
            poke: PokeConfig::default(),
            inference: InferenceConfig::default(),
            discord: DiscordConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProfileConfig {
    pub name: String,
    pub bio: String,
    pub avatar_url: Option<String>,
    pub links: Vec<ProfileLink>,
}

impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            name: "Neko".into(),
            bio: String::new(),
            avatar_url: None,
            links: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PokeConfig {
    /// Minimum seconds between two pokes from the same IP.
    pub per_ip_cooldown_secs: u64,
    /// Global cap per minute (all visitors together).
    pub global_per_minute: u32,
}

impl Default for PokeConfig {
    fn default() -> Self {
        Self {
            per_ip_cooldown_secs: 10,
            global_per_minute: 30,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DiscordConfig {
    /// Bot token. Empty / missing ⇒ the bot is skipped.
    pub bot_token: Option<String>,
    /// Your own Discord user id (the one to watch).
    pub user_id: Option<u64>,
}

impl Config {
    pub fn load(path: Option<&Path>) -> anyhow::Result<Self> {
        let mut cfg = match path {
            Some(p) => {
                let src = std::fs::read_to_string(p)
                    .with_context(|| format!("reading config {}", p.display()))?;
                toml::from_str(&src).with_context(|| format!("parsing config {}", p.display()))?
            }
            None => Config::default(),
        };
        // Environment overrides for container deployments.
        if let Ok(v) = std::env::var("NEKO_ADMIN_TOKEN") {
            cfg.admin_token = Some(v);
        }
        if let Ok(v) = std::env::var("NEKO_FRIEND_KEYS") {
            cfg.friend_keys = v
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
        }
        if let Ok(v) = std::env::var("NEKO_DISCORD_TOKEN") {
            cfg.discord.bot_token = Some(v);
        }
        cfg.tick_secs = cfg.tick_secs.max(1);
        Ok(cfg)
    }

    /// SHA-256 of the admin token, if any is configured.
    pub fn admin_hash(&self) -> Option<String> {
        self.admin_token_sha256
            .as_ref()
            .map(|h| h.to_ascii_lowercase())
            .or_else(|| {
                self.admin_token
                    .as_deref()
                    .filter(|t| !t.is_empty())
                    .map(sha256_hex)
            })
    }

    pub fn friend_hashes(&self) -> Vec<String> {
        self.friend_keys
            .iter()
            .filter(|k| !k.is_empty())
            .map(|k| sha256_hex(k))
            .collect()
    }
}
