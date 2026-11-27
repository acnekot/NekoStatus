//! Primary-device arbitration & offline detection.

mod common;

use common::*;
use nekostatus_inference::{InferenceConfig, arbitrate};
use nekostatus_protocol::*;

#[test]
fn active_desktop_beats_active_phone() {
    let now = noon();
    let v = once(
        now,
        &[coding_mac(now), phone(now).fg("com.xingin.xhs", "小红书")],
    );
    assert_eq!(v.primary_device.as_deref(), Some("mac"));
    assert_eq!(v.primary_reason, PrimaryReason::ActiveDesktop);
    assert_eq!(v.activity.kind, ActivityKind::Coding);
}

#[test]
fn desktop_idle_over_45s_hands_over_to_active_phone() {
    let now = noon();
    let v = once(
        now,
        &[
            coding_mac(now).idle(46),
            phone(now).fg("com.xingin.xhs", "小红书"),
        ],
    );
    assert_eq!(v.primary_device.as_deref(), Some("phone"));
    assert_eq!(v.primary_reason, PrimaryReason::ActiveMobile);
    assert_eq!(v.activity.kind, ActivityKind::Scrolling);
    assert_eq!(v.activity.detail.as_deref(), Some("小红书"));
}

#[test]
fn desktop_idle_exactly_45s_is_still_active() {
    let now = noon();
    let v = once(now, &[coding_mac(now).idle(45), phone(now)]);
    assert_eq!(v.primary_device.as_deref(), Some("mac"));
}

#[test]
fn locked_desktop_yields_to_phone() {
    let now = noon();
    let v = once(now, &[coding_mac(now).locked(), phone(now)]);
    assert_eq!(v.primary_reason, PrimaryReason::ActiveMobile);
}

#[test]
fn all_locked_with_audio_picks_the_playing_device() {
    let now = noon();
    let v = once(
        now,
        &[
            coding_mac(now).locked(),
            phone(now).off().playing("夜曲").headphones(),
        ],
    );
    assert_eq!(v.primary_device.as_deref(), Some("phone"));
    assert_eq!(v.primary_reason, PrimaryReason::MediaPlayback);
    assert_eq!(v.activity.kind, ActivityKind::ListeningMusic);
    assert_eq!(v.activity.label, "戴着耳机听歌");
    let np = v.now_playing.expect("now playing");
    assert_eq!(np.device_id, "phone");
    assert_eq!(np.media.title, "夜曲");
}

#[test]
fn speaker_music_has_plain_label() {
    let now = noon();
    let v = once(now, &[mac(now).locked().playing("x")]);
    assert_eq!(v.activity.kind, ActivityKind::ListeningMusic);
    assert_eq!(v.activity.label, "在听歌");
}

#[test]
fn passive_desktop_watching_video_when_phone_idle() {
    let now = noon();
    let v = once(
        now,
        &[
            mac(now).fg("com.colliderli.iina", "IINA").idle(900),
            phone(now).off(),
        ],
    );
    assert_eq!(v.primary_reason, PrimaryReason::PassiveDesktop);
    assert_eq!(v.activity.kind, ActivityKind::WatchingVideo);
    assert_eq!(v.activity.detail.as_deref(), Some("IINA"));
}

#[test]
fn active_phone_beats_passive_desktop() {
    let now = noon();
    let v = once(
        now,
        &[
            mac(now).fg("com.colliderli.iina", "IINA").idle(900),
            phone(now),
        ],
    );
    assert_eq!(v.primary_reason, PrimaryReason::ActiveMobile);
}

#[test]
fn least_idle_desktop_wins() {
    let now = noon();
    let v = once(
        now,
        &[
            coding_mac(now).idle(30),
            linux(now - 1000).fg("kitty", "kitty").idle(3),
        ],
    );
    assert_eq!(v.primary_device.as_deref(), Some("linux"));
}

#[test]
fn nothing_active_falls_back_to_most_recent() {
    let now = noon();
    let v = once(now, &[mac(now - 20_000).locked(), phone(now - 5_000).off()]);
    assert_eq!(v.primary_reason, PrimaryReason::MostRecent);
    assert_eq!(v.primary_device.as_deref(), Some("phone"));
}

#[test]
fn output_devices_carry_online_and_primary_flags() {
    let now = noon();
    let v = once(now, &[coding_mac(now), phone(now - 200_000)]);
    assert!(v.devices[0].online && v.devices[0].primary);
    assert!(!v.devices[1].online && !v.devices[1].primary);
}

#[test]
fn heartbeat_older_than_90s_is_offline() {
    let now = noon();
    let v = once(now, &[coding_mac(now - 90_001), phone(now - 300_000)]);
    assert_eq!(v.presence, Presence::Offline);
    assert_eq!(v.activity.kind, ActivityKind::Offline);
    assert_eq!(v.primary_reason, PrimaryReason::None);
    assert!(v.primary_device.is_none());
    assert!(v.devices.iter().all(|d| !d.online));
    assert!(!v.pokeable);
}

#[test]
fn heartbeat_exactly_90s_old_is_still_online() {
    let now = noon();
    let v = once(now, &[coding_mac(now - 90_000)]);
    assert_eq!(v.presence, Presence::Online);
    assert!(v.pokeable);
}

#[test]
fn stale_active_desktop_is_ignored_for_arbitration() {
    let now = noon();
    let v = once(now, &[coding_mac(now - 120_000), phone(now)]);
    assert_eq!(v.primary_device.as_deref(), Some("phone"));
}

#[test]
fn future_last_seen_counts_as_online() {
    let now = noon();
    let a = arbitrate(&InferenceConfig::default(), now, &[coding_mac(now + 5_000)]);
    assert_eq!(a.online, vec![true]);
}

#[test]
fn no_devices_at_all() {
    let v = once(noon(), &[]);
    assert_eq!(v.activity.kind, ActivityKind::Offline);
    assert!(v.devices.is_empty());
}
