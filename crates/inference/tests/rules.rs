//! Context rules: Discord, calls, games, work, phone, music, sleep, away.

mod common;

use common::*;
use nekostatus_protocol::*;

// ---------- Discord / calls / games ----------------------------------------

#[test]
fn discord_voice_beats_coding() {
    let now = noon();
    let d = discord_voice("General", "Cat Club");
    let v = once_with(now, &[coding_mac(now)], Some(&d), None);
    assert_eq!(v.activity.kind, ActivityKind::DiscordVoice);
    assert_eq!(v.activity.label, "在 Discord 语音开黑");
    assert_eq!(v.activity.context.as_deref(), Some("Cat Club · #General"));
    let p = v.redact_for_public();
    assert!(p.activity.context.is_none());
    assert!(p.discord.unwrap().voice.unwrap().channel.is_none());
}

#[test]
fn discord_voice_with_game_mentions_both() {
    let now = noon();
    let mut d = discord_voice("Raid", "Guild");
    d.activities = discord_playing("Deep Rock Galactic").activities;
    let v = once_with(now, &[coding_mac(now)], Some(&d), None);
    assert_eq!(v.activity.kind, ActivityKind::DiscordVoice);
    assert_eq!(v.activity.label, "边玩 Deep Rock Galactic 边语音开黑");
    assert_eq!(v.activity.detail.as_deref(), Some("Deep Rock Galactic"));
}

#[test]
fn discord_voice_counts_even_when_devices_are_offline() {
    let now = noon();
    let d = discord_voice("General", "Cat Club");
    let v = once_with(now, &[coding_mac(now - 600_000)], Some(&d), None);
    assert_eq!(v.activity.kind, ActivityKind::DiscordVoice);
    assert_eq!(v.presence, Presence::Online);
}

#[test]
fn discord_voice_ignored_when_discord_offline() {
    let now = noon();
    let mut d = discord_voice("General", "Cat Club");
    d.status = DiscordStatus::Offline;
    let v = once_with(now, &[coding_mac(now)], Some(&d), None);
    assert_eq!(v.activity.kind, ActivityKind::Coding);
}

#[test]
fn phone_call_beats_desktop_work() {
    let now = noon();
    let v = once(now, &[coding_mac(now), phone(now).off().in_call()]);
    assert_eq!(v.activity.kind, ActivityKind::InCall);
}

#[test]
fn stale_device_call_is_ignored() {
    let now = noon();
    let v = once(now, &[coding_mac(now), phone(now - 100_000).in_call()]);
    assert_eq!(v.activity.kind, ActivityKind::Coding);
}

#[test]
fn gaming_from_foreground_category() {
    let now = noon();
    let v = once(
        now,
        &[mac(now).fg("steam_app_1245620", "ELDEN RING").idle(0)],
    );
    assert_eq!(v.activity.kind, ActivityKind::Gaming);
    assert_eq!(v.activity.label, "正在玩 ELDEN RING");
    assert_eq!(v.activity.detail.as_deref(), Some("ELDEN RING"));
}

#[test]
fn gaming_from_discord_even_with_controller_idle() {
    let now = noon();
    let d = discord_playing("Hollow Knight");
    let v = once_with(
        now,
        &[
            mac(now).fg("unknown.game", "HK").idle(300),
            phone(now).off(),
        ],
        Some(&d),
        None,
    );
    assert_eq!(v.activity.kind, ActivityKind::Gaming);
    assert_eq!(v.activity.label, "正在玩 Hollow Knight");
}

#[test]
fn discord_game_ignored_when_desktop_is_locked() {
    let now = noon();
    let d = discord_playing("Hollow Knight");
    let v = once_with(now, &[mac(now).locked(), phone(now)], Some(&d), None);
    assert_eq!(v.activity.kind, ActivityKind::Scrolling);
}

#[test]
fn mobile_game() {
    let now = noon();
    let v = once(now, &[phone(now).fg("com.miHoYo.Yuanshen", "原神")]);
    assert_eq!(v.activity.kind, ActivityKind::Gaming);
}

// ---------- desktop work ----------------------------------------------------

#[test]
fn coding_carries_app_and_friend_only_title() {
    let now = noon();
    let v = once(now, &[coding_mac(now)]);
    assert_eq!(v.activity.kind, ActivityKind::Coding);
    assert_eq!(v.activity.detail.as_deref(), Some("VS Code"));
    assert_eq!(v.activity.context.as_deref(), Some("main.rs — nekostatus"));
    assert!(v.redact_for_public().activity.context.is_none());
}

#[test]
fn terminal_counts_as_coding() {
    let now = noon();
    let v = once(now, &[mac(now).fg("com.mitchellh.ghostty", "Ghostty")]);
    assert_eq!(v.activity.kind, ActivityKind::Coding);
}

#[test]
fn browser_on_video_site_is_watching_video() {
    let now = noon();
    for title in [
        "Never Gonna Give You Up - YouTube",
        "【4K】猫猫合集_哔哩哔哩_bilibili",
    ] {
        let v = once(now, &[browsing_mac(now).title(title)]);
        assert_eq!(v.activity.kind, ActivityKind::WatchingVideo, "{title}");
    }
}

#[test]
fn browser_without_title_is_researching() {
    let now = noon();
    let v = once(now, &[browsing_mac(now)]);
    assert_eq!(v.activity.kind, ActivityKind::Researching);
    assert_eq!(v.activity.label, "在查资料");
}

#[test]
fn private_app_reveals_nothing() {
    let now = noon();
    let v = once(now, &[mac(now).private_fg()]);
    assert_eq!(v.activity.kind, ActivityKind::Private);
    assert_eq!(v.activity.label, "处理私事中");
    assert!(v.activity.detail.is_none() && v.activity.context.is_none());
}

#[test]
fn music_app_in_front_while_playing() {
    let now = noon();
    let v = once(
        now,
        &[mac(now).fg("com.spotify.client", "Spotify").playing("x")],
    );
    assert_eq!(v.activity.kind, ActivityKind::ListeningMusic);
}

#[test]
fn other_apps_are_using_app() {
    let now = noon();
    let v = once(now, &[mac(now).fg("com.figma.Desktop", "Figma")]);
    assert_eq!(v.activity.kind, ActivityKind::UsingApp);
    assert_eq!(v.activity.label, "正在使用 Figma");
}

#[test]
fn desktop_without_foreground_info() {
    let now = noon();
    let v = once(now, &[mac(now)]);
    assert_eq!(v.activity.kind, ActivityKind::UsingApp);
}

#[test]
fn category_hint_from_agent_wins() {
    let now = noon();
    let mut m = mac(now).fg("com.internal.tool", "Tool");
    m.state.foreground.as_mut().unwrap().category = Some(AppCategory::Coding);
    assert_eq!(once(now, &[m]).activity.kind, ActivityKind::Coding);
}

// ---------- phone -----------------------------------------------------------

#[test]
fn late_night_phone_is_late_night_scrolling() {
    let now = at(1, 30, 0);
    let v = once(
        now,
        &[mac(now).locked(), phone(now).fg("com.xingin.xhs", "小红书")],
    );
    assert_eq!(v.activity.kind, ActivityKind::LateNightScrolling);
    assert_eq!(v.activity.label, "熬夜刷手机中");
}

#[test]
fn late_night_window_boundaries() {
    let v = once(at(0, 0, 0), &[phone(at(0, 0, 0))]);
    assert_eq!(v.activity.kind, ActivityKind::LateNightScrolling);
    let v = once(at(4, 59, 59), &[phone(at(4, 59, 59))]);
    assert_eq!(v.activity.kind, ActivityKind::LateNightScrolling);
    let v = once(at(5, 0, 0), &[phone(at(5, 0, 0))]);
    assert_eq!(v.activity.kind, ActivityKind::Scrolling);
    let v = once(at(23, 59, 0), &[phone(at(23, 59, 0))]);
    assert_eq!(v.activity.kind, ActivityKind::Scrolling);
}

#[test]
fn launcher_is_not_shown_as_detail() {
    let now = noon();
    let v = once(now, &[phone(now).fg("com.android.launcher3", "Launcher")]);
    assert_eq!(v.activity.kind, ActivityKind::Scrolling);
    assert!(v.activity.detail.is_none());
}

#[test]
fn phone_video_app() {
    let now = noon();
    let v = once(now, &[phone(now).fg("tv.danmaku.bili", "哔哩哔哩")]);
    assert_eq!(v.activity.kind, ActivityKind::WatchingVideo);
}

#[test]
fn private_app_on_phone() {
    let now = at(1, 0, 0);
    let v = once(now, &[phone(now).private_fg()]);
    assert_eq!(v.activity.kind, ActivityKind::Private);
}

// ---------- sleep / away / idle ----------------------------------------------

#[test]
fn night_everything_dark_is_sleeping() {
    let now = at(2, 0, 0);
    let v = once(
        now,
        &[mac(now).locked(), phone(now).off().battery(60, true)],
    );
    assert_eq!(v.activity.kind, ActivityKind::Sleeping);
    assert_eq!(v.presence, Presence::Idle);
    assert!(v.pokeable);
}

#[test]
fn sleep_window_without_charging() {
    let now = at(23, 45, 0);
    let v = once(now, &[phone(now).off().battery(60, false)]);
    assert_eq!(v.activity.kind, ActivityKind::Sleeping);
}

#[test]
fn charging_dark_phone_extends_sleep_into_the_morning() {
    let now = at(10, 0, 0);
    let v = once(now, &[phone(now).off().battery(95, true)]);
    assert_eq!(v.activity.kind, ActivityKind::Sleeping);
    let v = once(at(11, 0, 0), &[phone(at(11, 0, 0)).off().battery(95, true)]);
    assert_eq!(v.activity.kind, ActivityKind::Away, "window is half-open");
}

#[test]
fn morning_not_charging_and_away_is_out() {
    let now = at(10, 0, 0);
    let v = once(
        now,
        &[
            mac(now).locked(),
            phone(now).off().battery(70, false).zone(NetworkZone::Away),
        ],
    );
    assert_eq!(v.activity.kind, ActivityKind::Away);
    assert_eq!(v.activity.label, "外出中");
}

#[test]
fn daytime_phone_at_home_is_idle_not_away() {
    let now = noon();
    let v = once(now, &[phone(now).off().zone(NetworkZone::Home)]);
    assert_eq!(v.activity.kind, ActivityKind::Idle);
}

#[test]
fn desktop_screen_on_but_untouched_is_afk() {
    let now = noon();
    let v = once(now, &[coding_mac(now).idle(600), phone(now).off()]);
    assert_eq!(v.activity.kind, ActivityKind::Idle);
    assert_eq!(v.activity.label, "暂时离开");
    assert_eq!(v.presence, Presence::Idle);
}

#[test]
fn music_at_night_with_screens_off_is_music_not_sleep() {
    let now = at(2, 0, 0);
    let v = once(now, &[phone(now).off().playing("lofi").headphones()]);
    assert_eq!(v.activity.kind, ActivityKind::ListeningMusic);
}
