//! Multi-device primary/secondary arbitration.
//!
//! Priority:
//! 1. **ActiveDesktop** — screen on, unlocked, input within 45 s. Among
//!    several, the least idle (then most recently seen) wins.
//! 2. **ActiveMobile** — desktops idle/locked and a phone's screen is on.
//! 3. **PassiveDesktop** — desktop screen on & unlocked, idle, but visibly
//!    playing video or media (watching a film from the couch).
//! 4. **MediaPlayback** — everything locked/off, a device is playing audio.
//! 5. **MostRecent** — nothing active; the most recently seen online device.
//! 6. **None** — no device online.

use nekostatus_protocol::{DeviceClass, DeviceSnapshot, PrimaryReason, ScreenState, UnixMillis};

use crate::classify::looks_like_video;
use crate::config::InferenceConfig;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arbitration {
    /// Index into the device slice.
    pub primary: Option<usize>,
    pub reason: PrimaryReason,
    /// `online[i]` for every input device.
    pub online: Vec<bool>,
}

impl Arbitration {
    /// Someone is actually in front of a screen.
    pub fn user_present(&self) -> bool {
        matches!(
            self.reason,
            PrimaryReason::ActiveDesktop
                | PrimaryReason::ActiveMobile
                | PrimaryReason::PassiveDesktop
        )
    }

    pub fn any_online(&self) -> bool {
        self.online.iter().any(|o| *o)
    }
}

pub fn is_online(cfg: &InferenceConfig, now: UnixMillis, d: &DeviceSnapshot) -> bool {
    // Clock skew where last_seen > now still counts as online.
    now - d.last_seen <= cfg.offline_after_ms
}

pub fn is_active_desktop(cfg: &InferenceConfig, d: &DeviceSnapshot) -> bool {
    d.class() == DeviceClass::Desktop
        && d.state.screen == ScreenState::On
        && d.state.idle_secs <= cfg.desktop_idle_secs
}

pub fn is_active_mobile(d: &DeviceSnapshot) -> bool {
    d.class() == DeviceClass::Mobile && d.state.screen == ScreenState::On
}

pub fn is_passive_desktop(d: &DeviceSnapshot) -> bool {
    d.class() == DeviceClass::Desktop
        && d.state.screen == ScreenState::On
        && (d.state.media_playing() || d.state.foreground.as_ref().is_some_and(looks_like_video))
}

pub fn arbitrate(
    cfg: &InferenceConfig,
    now: UnixMillis,
    devices: &[DeviceSnapshot],
) -> Arbitration {
    let online: Vec<bool> = devices.iter().map(|d| is_online(cfg, now, d)).collect();
    let candidates = || devices.iter().enumerate().filter(|(i, _)| online[*i]);

    let pick = |reason: PrimaryReason, idx: Option<usize>| idx.map(|i| (i, reason));

    let chosen = pick(
        PrimaryReason::ActiveDesktop,
        candidates()
            .filter(|(_, d)| is_active_desktop(cfg, d))
            .max_by_key(|(_, d)| (std::cmp::Reverse(d.state.idle_secs), d.last_seen))
            .map(|(i, _)| i),
    )
    .or_else(|| {
        pick(
            PrimaryReason::ActiveMobile,
            candidates()
                .filter(|(_, d)| is_active_mobile(d))
                .max_by_key(|(_, d)| (std::cmp::Reverse(d.state.idle_secs), d.last_seen))
                .map(|(i, _)| i),
        )
    })
    .or_else(|| {
        pick(
            PrimaryReason::PassiveDesktop,
            candidates()
                .filter(|(_, d)| is_passive_desktop(d))
                .max_by_key(|(_, d)| d.last_seen)
                .map(|(i, _)| i),
        )
    })
    .or_else(|| {
        pick(
            PrimaryReason::MediaPlayback,
            candidates()
                .filter(|(_, d)| d.state.media_playing())
                .max_by_key(|(_, d)| d.last_seen)
                .map(|(i, _)| i),
        )
    })
    .or_else(|| {
        pick(
            PrimaryReason::MostRecent,
            candidates()
                .max_by_key(|(_, d)| d.last_seen)
                .map(|(i, _)| i),
        )
    });

    match chosen {
        Some((i, reason)) => Arbitration {
            primary: Some(i),
            reason,
            online,
        },
        None => Arbitration {
            primary: None,
            reason: PrimaryReason::None,
            online,
        },
    }
}
