//! The agent main loop.
//!
//! * `Signal::Changed` (app switch) → report after a 2.5 s quiet period
//!   (capped at 10 s so a flapping window can't starve reporting).
//! * `Signal::Urgent` (screen on/off/lock) → report immediately.
//! * Otherwise a keepalive heartbeat every 45 s.
//! * Network failure → exponential backoff 2 s … 2 min, newest state wins.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nekostatus_privacy::PrivacyEngine;
use nekostatus_protocol::{
    DeviceState, ForegroundApp, Heartbeat, HeartbeatAck, MAX_OPEN_APPS, NetworkZone, OpenApp,
    OverrideMode, OverrideRequest, Platform,
};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};

use crate::client::ApiClient;
use crate::collector::{Collector, RawSnapshot, Signal};
use crate::config::{AgentConfig, paths};
use crate::control::{self, AgentStatus, ControlRequest, ControlResponse};
use crate::discord::{self, RpcHandle, RpcUpdate};
use nekostatus_privacy::RawForeground;

const MAX_DEBOUNCE_WAIT: Duration = Duration::from_secs(3);
const MAX_BACKOFF: Duration = Duration::from_secs(120);

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Turns raw samples into sanitized heartbeats. Pure apart from `now_ms`.
pub struct HeartbeatBuilder {
    pub privacy: PrivacyEngine,
    pub labels: HashMap<String, String>,
    pub report_zone: bool,
    pub report_apps: bool,
    pub platform: Platform,
    pub device_name: String,
    seq: u64,
}

impl HeartbeatBuilder {
    pub fn new(cfg: &AgentConfig, platform: Platform, device_name: String) -> anyhow::Result<Self> {
        Ok(Self {
            privacy: PrivacyEngine::new(cfg.privacy.clone())?,
            labels: cfg.app_labels.clone(),
            report_zone: !(cfg.privacy.network.home.is_empty()
                && cfg.privacy.network.work.is_empty()),
            report_apps: cfg.report_open_apps,
            platform,
            device_name,
            seq: 0,
        })
    }

    fn sanitize(&self, mut f: RawForeground) -> ForegroundApp {
        if let Some(label) = self.labels.get(&f.app_id) {
            f.app_name = label.clone();
        }
        self.privacy.sanitize_foreground(&f).app
    }

    /// Sanitize the app list: blacklisted apps collapse into one private
    /// entry, duplicates (same app id) are merged.
    fn sanitize_apps(&self, raw: Vec<crate::collector::RawApp>) -> Vec<OpenApp> {
        let mut out: Vec<OpenApp> = Vec::new();
        for r in raw {
            let app = self.sanitize(r.app);
            match out.iter_mut().find(|o| o.app.app_id == app.app_id) {
                Some(existing) => existing.focused |= r.focused,
                None => out.push(OpenApp {
                    app,
                    focused: r.focused,
                }),
            }
        }
        out.truncate(MAX_OPEN_APPS);
        out
    }

    pub fn build(&mut self, raw: RawSnapshot) -> Heartbeat {
        self.seq += 1;
        let foreground = raw.foreground.map(|f| self.sanitize(f));
        let apps = if self.report_apps {
            self.sanitize_apps(raw.apps)
        } else {
            Vec::new()
        };
        let network = match raw.wifi {
            Some(ssid) if self.report_zone => Some(self.privacy.map_network(ssid.as_deref())),
            _ => None,
        }
        .filter(|z| *z != NetworkZone::Unknown);
        Heartbeat {
            platform: self.platform,
            sent_at: now_ms(),
            seq: self.seq,
            device_name: Some(self.device_name.clone()),
            agent_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            state: DeviceState {
                foreground,
                screen: raw.screen,
                idle_secs: raw.idle_secs,
                battery: raw.battery,
                media: raw.media,
                audio: raw.audio,
                network,
                load_avg: raw.load_avg,
                apps,
            },
        }
    }
}

/// Sample once and return what *would* be sent (for `nekostatus-agent preview`).
pub fn preview<C: Collector>(cfg: &AgentConfig, mut collector: C) -> anyhow::Result<Heartbeat> {
    let name = cfg
        .device_name
        .clone()
        .unwrap_or_else(|| collector.device_name());
    let mut b = HeartbeatBuilder::new(cfg, collector.platform(), name)?;
    Ok(b.build(collector.sample()))
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = async { match term.as_mut() { Some(t) => { t.recv().await; } None => std::future::pending().await } } => {},
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Run the agent until Ctrl-C / SIGTERM.
pub async fn run<C: Collector>(cfg: AgentConfig, mut collector: C) -> anyhow::Result<()> {
    cfg.validate()?;
    let api = ApiClient::new(&cfg.server, &cfg.token)?;
    let name = cfg
        .device_name
        .clone()
        .unwrap_or_else(|| collector.device_name());
    let mut builder = HeartbeatBuilder::new(&cfg, collector.platform(), name)?;

    let (sig_tx, mut sig_rx) = mpsc::unbounded_channel();
    collector.start(sig_tx)?;
    let collector = Arc::new(Mutex::new(collector));

    let (ctl_tx, mut ctl_rx) = mpsc::channel(16);
    let endpoint = paths::control_endpoint(Some(&cfg));
    tokio::spawn(async move {
        if let Err(e) = control::serve(endpoint, ctl_tx).await {
            tracing::warn!("control channel unavailable: {e:#}");
        }
    });

    let rpc: Option<RpcHandle> = cfg.discord.enabled.then(|| {
        let h = discord::spawn(cfg.discord.clone());
        let (vtx, mut vrx) = mpsc::channel(4);
        let follower = api.clone();
        tokio::spawn(async move { follower.follow_state(vtx).await });
        let h2 = h.clone();
        tokio::spawn(async move {
            while let Some(v) = vrx.recv().await {
                h2.send(RpcUpdate::View(Box::new(v)));
            }
        });
        h
    });

    let mut status = AgentStatus {
        version: env!("CARGO_PKG_VERSION").into(),
        server: cfg.server.clone(),
        started_at: now_ms(),
        ..Default::default()
    };
    let debounce = Duration::from_millis(cfg.debounce_ms);
    let keepalive = Duration::from_secs(cfg.keepalive_secs);
    let mut next_send = Instant::now();
    let mut debounce_at: Option<Instant> = None;
    let mut first_change: Option<Instant> = None;
    let mut backoff = Duration::from_secs(2);
    tracing::info!(server = %cfg.server, "agent started");

    let shutdown = shutdown_signal();
    tokio::pin!(shutdown);

    loop {
        let wake = debounce_at.map_or(next_send, |d| d.min(next_send));
        tokio::select! {
            Some(sig) = sig_rx.recv() => {
                let now = Instant::now();
                match sig {
                    Signal::Urgent => {
                        next_send = now;
                        debounce_at = None;
                        first_change = None;
                    }
                    Signal::Changed => {
                        let first = *first_change.get_or_insert(now);
                        debounce_at = Some((now + debounce).min(first + MAX_DEBOUNCE_WAIT));
                    }
                }
            }
            Some((req, reply)) = ctl_rx.recv() => {
                let resp = match req {
                    ControlRequest::Status => {
                        let mut s = status.clone();
                        s.discord = rpc.as_ref().map_or("disabled".into(), |r| r.state.lock().expect("lock").clone());
                        ControlResponse { ok: true, message: None, status: Some(s) }
                    }
                    ControlRequest::Pause => {
                        status.paused = true;
                        ControlResponse::ok("paused — this device will show offline within 90 s")
                    }
                    ControlRequest::Resume => {
                        status.paused = false;
                        next_send = Instant::now();
                        ControlResponse::ok("resumed")
                    }
                    ControlRequest::Flush => {
                        next_send = Instant::now();
                        ControlResponse::ok("heartbeat queued")
                    }
                    ControlRequest::Override { mode, text, duration_secs } => {
                        let req = OverrideRequest { mode, text, emoji: None, duration_secs };
                        match api.set_override(&req).await {
                            Ok(v) => {
                                status.manual = v.manual.clone();
                                if let Some(r) = &rpc {
                                    r.send(RpcUpdate::Stealth(mode == OverrideMode::Stealth));
                                }
                                ControlResponse::ok(format!("{} {}", v.activity.emoji, v.activity.label))
                            }
                            Err(e) => ControlResponse::err(format!("{e:#}")),
                        }
                    }
                };
                let _ = reply.send(resp);
            }
            () = sleep_until(wake) => {
                debounce_at = None;
                first_change = None;
                if status.paused {
                    next_send = Instant::now() + keepalive;
                    continue;
                }
                let c = collector.clone();
                let raw = match tokio::task::spawn_blocking(move || c.lock().expect("collector lock").sample()).await {
                    Ok(r) => r,
                    Err(e) => {
                        tracing::error!("collector panicked: {e}");
                        next_send = Instant::now() + backoff;
                        continue;
                    }
                };
                let hb = builder.build(raw);
                match api.heartbeat(&hb).await {
                    Ok(ack) => {
                        on_ack(&mut status, &ack, rpc.as_ref());
                        status.last_heartbeat = Some(hb);
                        status.sent += 1;
                        status.last_ok_at = Some(now_ms());
                        status.last_error = None;
                        backoff = Duration::from_secs(2);
                        next_send = Instant::now() + keepalive;
                    }
                    Err(e) => {
                        tracing::warn!("heartbeat failed: {e:#} (retry in {}s)", backoff.as_secs());
                        status.last_error = Some(format!("{e:#}"));
                        next_send = Instant::now() + backoff;
                        backoff = (backoff * 2).min(MAX_BACKOFF);
                    }
                }
            }
            () = &mut shutdown => {
                tracing::info!("agent stopping");
                break;
            }
        }
    }
    Ok(())
}

fn on_ack(status: &mut AgentStatus, ack: &HeartbeatAck, rpc: Option<&RpcHandle>) {
    let stealth_now = ack
        .manual
        .as_ref()
        .is_some_and(|m| m.mode == OverrideMode::Stealth);
    let stealth_before = status
        .manual
        .as_ref()
        .is_some_and(|m| m.mode == OverrideMode::Stealth);
    if let Some(r) = rpc
        && stealth_now != stealth_before
    {
        r.send(RpcUpdate::Stealth(stealth_now));
    }
    status.device_id = Some(ack.device_id.clone());
    status.primary_device = ack.primary_device.clone();
    status.manual = ack.manual.clone();
}

#[cfg(test)]
mod tests {
    use super::*;
    use nekostatus_privacy::RawForeground;

    fn builder(toml: &str) -> HeartbeatBuilder {
        let cfg = AgentConfig::parse(toml).unwrap();
        HeartbeatBuilder::new(&cfg, Platform::Android, "Pixel".into()).unwrap()
    }

    #[test]
    fn heartbeat_is_sanitized_and_labelled() {
        let mut b = builder(
            r#"
            [app_labels]
            "com.xingin.xhs" = "小红书"
            [privacy.network]
            home = ["Neko*"]
            "#,
        );
        let raw = RawSnapshot {
            foreground: Some(RawForeground::new("com.xingin.xhs", "xhs").title("某人的笔记")),
            wifi: Some(Some("Neko-5G".into())),
            ..Default::default()
        };
        let hb = b.build(raw);
        let fg = hb.state.foreground.unwrap();
        assert_eq!(fg.app_name, "小红书");
        assert!(fg.title.is_none(), "default deny");
        assert_eq!(hb.state.network, Some(NetworkZone::Home));
        assert_eq!(hb.seq, 1);
        let json = serde_json::to_string(&b.build(RawSnapshot {
            wifi: Some(Some("Neko-5G".into())),
            ..Default::default()
        }))
        .unwrap();
        assert!(!json.contains("Neko-5G"), "SSID must never be sent");
    }

    #[test]
    fn app_list_is_sanitized_and_deduped() {
        use crate::collector::RawApp;
        let mut b = builder("[[privacy.allow]]\napp = \"code\"\n");
        let app = |id: &str, name: &str, title: &str, focused| RawApp {
            app: RawForeground::new(id, name).title(title),
            focused,
        };
        let hb = b.build(RawSnapshot {
            apps: vec![
                app("code", "VS Code", "main.rs", true),
                app("chrome", "Chrome", "secret tab", false),
                app("weixin", "微信", "小明", false),
                app("1password", "1Password", "Vault", false),
                app("code", "VS Code", "other.rs", false),
            ],
            ..Default::default()
        });
        let apps = hb.state.apps;
        assert_eq!(apps.len(), 4, "{apps:?}");
        assert_eq!(apps[0].app.title.as_deref(), Some("main.rs"));
        assert!(apps[0].focused);
        assert!(apps[1].app.title.is_none(), "chrome not allow-listed");
        assert_eq!(apps[2].app.app_name, "微信", "sensitive apps keep their name");
        assert!(!apps[2].app.private && apps[2].app.title.is_none());
        assert_eq!(apps[3].app.app_name, "1Password");
        let json = serde_json::to_string(&apps).unwrap();
        assert!(!json.contains("小明") && !json.contains("Vault") && !json.contains("secret"));

        let mut off = builder("report_open_apps = false");
        let hb = off.build(RawSnapshot {
            apps: vec![app("code", "VS Code", "x", true)],
            ..Default::default()
        });
        assert!(hb.state.apps.is_empty());
    }

    #[test]
    fn zone_not_reported_without_network_rules() {
        let mut b = builder("");
        let hb = b.build(RawSnapshot {
            wifi: Some(Some("x".into())),
            ..Default::default()
        });
        assert_eq!(hb.state.network, None);
    }

    #[test]
    fn sensitive_app_shows_name_only() {
        let mut b = builder("");
        let hb = b.build(RawSnapshot {
            foreground: Some(RawForeground::new("com.tencent.mm", "微信").title("小明")),
            ..Default::default()
        });
        let fg = hb.state.foreground.unwrap();
        assert!(!fg.private);
        assert_eq!(fg.app_name, "微信");
        assert!(fg.title.is_none());
    }

    #[test]
    fn user_blacklist_becomes_private() {
        let mut b = builder("[[privacy.deny]]\napp = \"com.example.diary\"\n");
        let hb = b.build(RawSnapshot {
            foreground: Some(RawForeground::new("com.example.diary", "Diary").title("x")),
            ..Default::default()
        });
        assert!(hb.state.foreground.unwrap().private);
    }
}
