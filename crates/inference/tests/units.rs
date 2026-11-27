//! Small pure helpers: classification, time windows, config.

use nekostatus_inference::*;
use nekostatus_protocol::{AppCategory, ForegroundApp};

#[test]
fn classify_table() {
    let cases = [
        ("com.microsoft.VSCode", "Code", AppCategory::Coding),
        ("dev.zed.Zed", "Zed", AppCategory::Coding),
        ("com.jetbrains.rustrover", "RustRover", AppCategory::Coding),
        ("jetbrains-idea", "IntelliJ IDEA", AppCategory::Coding),
        ("kitty", "kitty", AppCategory::Terminal),
        ("com.termux", "Termux", AppCategory::Terminal),
        ("com.google.Chrome", "Google Chrome", AppCategory::Browser),
        ("firefox", "Firefox", AppCategory::Browser),
        ("com.android.chrome", "Chrome", AppCategory::Browser),
        ("tv.danmaku.bili", "哔哩哔哩", AppCategory::Video),
        ("com.spotify.client", "Spotify", AppCategory::Music),
        ("com.netease.cloudmusic", "网易云音乐", AppCategory::Music),
        ("steam_app_570", "Dota 2", AppCategory::Game),
        ("com.tencent.tmgp.sgame", "王者荣耀", AppCategory::Game),
        ("com.hnc.Discord", "Discord", AppCategory::Chat),
        ("com.xingin.xhs", "小红书", AppCategory::Social),
        ("md.obsidian", "Obsidian", AppCategory::Office),
        ("com.figma.Desktop", "Figma", AppCategory::Design),
        ("com.apple.finder", "Finder", AppCategory::System),
        ("com.example.unknown", "Whatever", AppCategory::Other),
    ];
    for (id, name, want) in cases {
        assert_eq!(classify_ids(id, name), want, "{id} / {name}");
    }
}

#[test]
fn classify_avoids_substring_false_positives() {
    // "code" must not match "vscode-like-but-not" style names by substring.
    assert_eq!(
        classify_ids("com.example.barcode", "Barcode Scanner"),
        AppCategory::Other
    );
    assert_eq!(
        classify_ids("com.example.arcade", "Arcade"),
        AppCategory::Other
    );
}

#[test]
fn classify_respects_hint_and_private_flag() {
    let hinted = ForegroundApp::new("x", "x").with_category(AppCategory::Game);
    assert_eq!(classify(&hinted), AppCategory::Game);
    let mut p = ForegroundApp::new("com.microsoft.VSCode", "Code");
    p.private = true;
    assert_eq!(classify(&p), AppCategory::Private);
}

#[test]
fn video_titles() {
    assert!(is_video_title("Lofi Girl - YouTube"));
    assert!(is_video_title("某视频_哔哩哔哩_bilibili"));
    assert!(is_video_title("Twitch"));
    assert!(!is_video_title("docs.rs — tokio::sync::broadcast"));
}

#[test]
fn time_window_wraps_midnight() {
    let w = TimeWindow::hm(23, 30, 7, 30);
    assert!(w.contains(23 * 60 + 30));
    assert!(w.contains(0));
    assert!(w.contains(7 * 60 + 29));
    assert!(!w.contains(7 * 60 + 30));
    assert!(!w.contains(12 * 60));
    let d = TimeWindow::hm(9, 0, 17, 0);
    assert!(d.contains(9 * 60) && !d.contains(17 * 60) && !d.contains(8 * 60));
}

#[test]
fn local_minute_handles_offsets_and_pre_epoch() {
    assert_eq!(local_minute_of_day(0, 0), 0);
    assert_eq!(local_minute_of_day(0, 8 * 3600), 8 * 60);
    assert_eq!(local_minute_of_day(0, -5 * 3600), 19 * 60);
    assert_eq!(local_minute_of_day(-60_000, 0), 23 * 60 + 59);
}

#[test]
fn config_defaults_and_partial_override() {
    let c = InferenceConfig::default();
    assert_eq!(c.offline_after_ms, 90_000);
    assert_eq!(c.desktop_idle_secs, 45);
    assert_eq!(c.hysteresis_ms, 10_000);
    assert_eq!(c.deep_flow_ms, 45 * 60_000);
    let c: InferenceConfig =
        serde_json::from_str(r#"{"hysteresis_ms": 5000, "utc_offset_secs": 28800}"#).unwrap();
    assert_eq!(c.hysteresis_ms, 5000);
    assert_eq!(c.offline_after_ms, 90_000);
}
