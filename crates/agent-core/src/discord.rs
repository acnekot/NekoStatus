//! Discord Rich Presence over the **local IPC** socket/pipe of the Discord
//! desktop client. Never uses a user token.
//!
//! Shows the *public* view of the arbitrated state, so when the phone is the
//! primary device a desktop left running mirrors the phone ("跨端代发").
//! Stealth clears the activity immediately.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use discord_rich_presence::activity::{Activity, Assets, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use nekostatus_protocol::{ActivityKind, DeviceClass, InferredView, OverrideMode, Presence};

use crate::config::DiscordRpcConfig;

/// What we want Discord to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcActivity {
    pub details: String,
    pub state: Option<String>,
    pub start_ms: i64,
}

/// Pure decision function (unit-tested).
pub fn desired_activity(view: &InferredView, mirror_mobile: bool) -> Option<RpcActivity> {
    if view
        .manual
        .as_ref()
        .is_some_and(|m| m.mode == OverrideMode::Stealth)
    {
        return None;
    }
    let p = view.redact_for_public();
    if p.presence == Presence::Offline {
        return None;
    }
    // Discord already shows these itself; echoing them would be noise.
    if matches!(
        p.activity.kind,
        ActivityKind::Offline
            | ActivityKind::Stealth
            | ActivityKind::DiscordVoice
            | ActivityKind::Gaming
    ) {
        return None;
    }
    let primary = p.devices.iter().find(|d| d.primary);
    let on_phone = primary.is_some_and(|d| d.class() == DeviceClass::Mobile);
    if on_phone && !mirror_mobile {
        return None;
    }
    let details = format!("{} {}", p.activity.emoji, p.activity.label);
    let state = match (&p.activity.detail, primary) {
        (Some(d), Some(dev)) if on_phone => Some(format!("📱 {} · {d}", dev.name)),
        (None, Some(dev)) if on_phone => Some(format!("📱 {}", dev.name)),
        (Some(d), _) => Some(d.clone()),
        _ => None,
    };
    Some(RpcActivity {
        details,
        state,
        start_ms: p.since,
    })
}

pub enum RpcUpdate {
    View(Box<InferredView>),
    /// Stealth toggled locally — clear right away, don't wait for the stream.
    Stealth(bool),
}

#[derive(Clone)]
pub struct RpcHandle {
    tx: Sender<RpcUpdate>,
    pub state: Arc<Mutex<String>>,
}

impl RpcHandle {
    pub fn send(&self, u: RpcUpdate) {
        let _ = self.tx.send(u);
    }
}

/// Spawn the RPC worker thread (Discord IPC is blocking).
pub fn spawn(cfg: DiscordRpcConfig) -> RpcHandle {
    let (tx, rx) = channel();
    let state = Arc::new(Mutex::new("starting".to_owned()));
    let st = state.clone();
    std::thread::Builder::new()
        .name("discord-rpc".into())
        .spawn(move || worker(cfg, rx, st))
        .expect("spawn discord thread");
    RpcHandle { tx, state }
}

fn worker(cfg: DiscordRpcConfig, rx: Receiver<RpcUpdate>, state: Arc<Mutex<String>>) {
    let set_state = |s: &str| *state.lock().expect("lock") = s.to_owned();
    let mut client: Option<DiscordIpcClient> = None;
    let mut desired: Option<RpcActivity> = None;
    let mut shown: Option<Option<RpcActivity>> = None; // None = unknown
    let mut stealth = false;

    loop {
        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(RpcUpdate::View(v)) => {
                stealth = v
                    .manual
                    .as_ref()
                    .is_some_and(|m| m.mode == OverrideMode::Stealth);
                desired = desired_activity(&v, cfg.mirror_mobile);
            }
            Ok(RpcUpdate::Stealth(on)) => {
                stealth = on;
                if on {
                    desired = None;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if stealth {
            desired = None;
        }

        if client.is_none() {
            let mut c = DiscordIpcClient::new(&cfg.client_id);
            match c.connect() {
                Ok(()) => {
                    tracing::info!("discord rpc connected");
                    client = Some(c);
                    shown = None;
                }
                Err(_) => {
                    set_state("discord not running");
                    continue;
                }
            }
        }
        if shown.as_ref() == Some(&desired) {
            continue;
        }
        let c = client.as_mut().expect("connected above");
        let res = match &desired {
            None => c.clear_activity(),
            Some(a) => {
                let mut act = Activity::new()
                    .details(a.details.as_str())
                    .timestamps(Timestamps::new().start(a.start_ms));
                if let Some(s) = &a.state {
                    act = act.state(s.as_str());
                }
                if let Some(img) = &cfg.large_image {
                    act = act.assets(
                        Assets::new()
                            .large_image(img.as_str())
                            .large_text("NEKOSTATUS"),
                    );
                }
                c.set_activity(act)
            }
        };
        match res {
            Ok(()) => {
                set_state(if desired.is_some() {
                    "showing"
                } else {
                    "cleared"
                });
                shown = Some(desired.clone());
            }
            Err(e) => {
                tracing::debug!("discord rpc error: {e}");
                let _ = c.close();
                client = None;
                set_state("reconnecting");
            }
        }
    }
    if let Some(mut c) = client {
        let _ = c.clear_activity();
        let _ = c.close();
    }
}

#[cfg(test)]
mod tests {
    use super::desired_activity;
    use nekostatus_protocol::*;

    fn view(kind: ActivityKind, primary: Platform) -> InferredView {
        InferredView {
            audience: Audience::Friend,
            presence: Presence::Online,
            activity: Activity::of(kind)
                .detail("小红书")
                .maybe_context(Some("secret title")),
            since: 1000,
            underlying: None,
            primary_device: Some("p".into()),
            primary_reason: PrimaryReason::ActiveMobile,
            devices: vec![DeviceSnapshot {
                id: "p".into(),
                name: "Pixel 9".into(),
                platform: primary,
                last_seen: 0,
                online: true,
                primary: true,
                state: DeviceState::default(),
            }],
            now_playing: None,
            discord: None,
            manual: None,
            pokeable: true,
            updated_at: 2000,
        }
    }

    #[test]
    fn mirrors_phone_state_without_private_context() {
        let a = desired_activity(&view(ActivityKind::Scrolling, Platform::Android), true).unwrap();
        assert_eq!(a.details, "📱 在刷手机");
        assert_eq!(a.state.as_deref(), Some("📱 Pixel 9 · 小红书"));
        assert_eq!(a.start_ms, 1000);
        assert!(!format!("{a:?}").contains("secret"));
        assert!(
            desired_activity(&view(ActivityKind::Scrolling, Platform::Android), false).is_none()
        );
    }

    #[test]
    fn stealth_offline_and_discord_native_kinds_clear() {
        let mut v = view(ActivityKind::Coding, Platform::Macos);
        assert!(desired_activity(&v, true).is_some());
        v.manual = Some(ManualOverride::new(OverrideMode::Stealth, 0));
        v.activity = Activity::of(ActivityKind::Stealth);
        assert!(desired_activity(&v, true).is_none());
        assert!(
            desired_activity(&view(ActivityKind::DiscordVoice, Platform::Macos), true).is_none()
        );
        let mut off = view(ActivityKind::Offline, Platform::Macos);
        off.presence = Presence::Offline;
        assert!(desired_activity(&off, true).is_none());
    }
}
