//! Pure parsers for `logcat -b events` and assorted `dumpsys` outputs.
//! Formats differ across Android versions/OEMs, so every parser is lenient
//! and returns `None` rather than guessing.

use std::sync::LazyLock;

use nekostatus_protocol::{AudioOutput, MediaInfo};
use regex::Regex;

/// Event-buffer tags we subscribe to.
pub const LOGCAT_TAGS: &[&str] = &[
    "wm_set_resumed_activity",
    "wm_resume_activity",
    "wm_on_resume_called",
    "wm_on_top_resumed_gained_called",
    "am_set_resumed_activity",
    "am_resume_activity",
    "am_on_resume_called",
    "power_screen_state",
    "screen_toggled",
];

/// Tags that mean "an activity came to the front".
const RESUME_TAGS: &[&str] = &[
    "wm_set_resumed_activity",
    "wm_resume_activity",
    "wm_on_resume_called",
    "wm_on_top_resumed_gained_called",
    "am_set_resumed_activity",
    "am_resume_activity",
    "am_on_resume_called",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEvent {
    /// An activity resumed. `Some(package)` when the line carried a
    /// `pkg/Activity` component; `None` when only a class name is known.
    Resumed(Option<String>),
    Screen(bool),
}

fn payload<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    let i = line.find(tag)?;
    let rest = &line[i + tag.len()..];
    // brief: "I/tag( 123): [..]"   threadtime: "... I tag: [..]"
    let rest = rest.find(':').map_or(rest, |j| &rest[j + 1..]);
    Some(rest.trim())
}

fn fields(p: &str) -> Vec<&str> {
    p.trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(str::trim)
        .collect()
}

/// Parse one `logcat -b events` line.
pub fn parse_logcat_line(line: &str) -> Option<LogEvent> {
    for tag in ["power_screen_state", "screen_toggled"] {
        if let Some(p) = payload(line, tag) {
            let first = fields(p).first()?.parse::<i64>().ok()?;
            return Some(LogEvent::Screen(first != 0));
        }
    }
    for tag in RESUME_TAGS.iter().copied() {
        if let Some(p) = payload(line, tag) {
            let pkg = fields(p)
                .into_iter()
                .find_map(|f| f.split_once('/').map(|(pkg, _)| pkg.to_owned()))
                .filter(|p| is_package(p));
            return Some(LogEvent::Resumed(pkg));
        }
    }
    None
}

fn is_package(s: &str) -> bool {
    s.contains('.')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
}

/// `dumpsys activity activities` → package of the resumed activity.
pub fn parse_resumed_package(dump: &str) -> Option<String> {
    for key in ["topResumedActivity", "mResumedActivity", "ResumedActivity"] {
        for line in dump.lines().filter(|l| l.contains(key)) {
            if let Some(pkg) = line
                .split_whitespace()
                .find_map(|t| {
                    t.split_once('/')
                        .map(|(p, _)| p.trim_start_matches('{').to_owned())
                })
                .filter(|p| is_package(p))
            {
                return Some(pkg);
            }
        }
    }
    None
}

static RECENT_A_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[AI]=(?:\d+:)?([A-Za-z0-9_.]+)").expect("valid regex"));

/// Launchers and system UI are not "apps in use".
pub fn is_system_package(pkg: &str) -> bool {
    pkg.contains("launcher")
        || matches!(
            pkg,
            "com.miui.home"
                | "com.android.systemui"
                | "com.google.android.apps.nexuslauncher"
                | "com.huawei.android.launcher"
                | "com.oppo.launcher"
                | "com.sec.android.app.launcher"
                | "com.android.settings.intelligence"
                | "android"
        )
}

/// `dumpsys activity recents` → packages of recent tasks, most recent first.
pub fn parse_recent_packages(dump: &str) -> Vec<String> {
    fn push(out: &mut Vec<String>, p: &str) {
        if is_package(p) && !is_system_package(p) && !out.iter().any(|o| o == p) {
            out.push(p.to_owned());
        }
    }
    let mut out: Vec<String> = Vec::new();
    for line in dump
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("* Recent #"))
    {
        if line.contains("type=home") || line.contains("type=recents") {
            continue;
        }
        if let Some(c) = RECENT_A_RE.captures(line) {
            push(&mut out, &c[1]);
        }
    }
    if out.is_empty() {
        for line in dump.lines().map(str::trim) {
            if let Some(rest) = line.strip_prefix("realActivity=")
                && let Some((pkg, _)) = rest.trim_start_matches('{').split_once('/')
            {
                push(&mut out, pkg);
            }
        }
    }
    out
}

/// `dumpsys power` → is the device awake (screen on)?
pub fn parse_awake(dump: &str) -> Option<bool> {
    dump.lines().find_map(|l| {
        let l = l.trim();
        let v = l
            .strip_prefix("mWakefulness=")
            .or_else(|| l.strip_prefix("getWakefulnessLocked()="))?;
        Some(v.trim() == "Awake")
    })
}

/// Parse Android `TimeUtils.formatDuration` style text: `+1h2m3s456ms`.
pub fn parse_duration_ms(s: &str) -> Option<u64> {
    let s = s.trim().trim_start_matches(['+', '-']);
    if s.is_empty() {
        return None;
    }
    let mut total: u64 = 0;
    let mut num = String::new();
    let mut chars = s.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            num.push(c);
            continue;
        }
        let n: u64 = num.parse().ok()?;
        num.clear();
        let unit_ms = match c {
            'd' => 86_400_000,
            'h' => 3_600_000,
            's' => 1000,
            'm' if chars.peek() == Some(&'s') => {
                chars.next();
                1
            }
            'm' => 60_000,
            _ => return None,
        };
        total += n * unit_ms;
        any = true;
    }
    if !num.is_empty() {
        return None;
    }
    any.then_some(total)
}

/// `dumpsys power` → seconds since the last touch/user activity.
///
/// Handles both formats:
/// * Android ≤ 13: `mLastUserActivityTime=+4m12s303ms ago (42530617)`
/// * Android 14+ (`TimeUtils.formatUptime`): `mLastUserActivityTime=42530617 (252303 ms ago)`,
///   `… (now)` or `… (in 12 ms)`.
pub fn parse_idle_secs(dump: &str) -> Option<u64> {
    let line = dump
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("mLastUserActivityTime="))?;
    if let Some(caps) = IDLE_MS_RE.captures(line) {
        return caps[1].parse::<u64>().ok().map(|ms| ms / 1000);
    }
    if line.contains("(now)") || line.contains("(in ") {
        return Some(0);
    }
    let toks: Vec<&str> = line.split_whitespace().collect();
    let ago = toks.iter().position(|t| t.trim_end_matches(')') == "ago")?;
    let tok = toks.get(ago.checked_sub(1)?)?;
    let tok = tok
        .trim_start_matches("mLastUserActivityTime=")
        .trim_start_matches('(');
    parse_duration_ms(tok).map(|ms| ms / 1000)
}

static IDLE_MS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\((\d+) ms ago\)").expect("valid regex"));

/// `dumpsys window policy` → is the keyguard (lock screen) showing?
pub fn parse_keyguard(dump: &str) -> bool {
    let lines: Vec<&str> = dump.lines().map(str::trim).collect();
    if lines.iter().any(|l| {
        l.contains("mShowingLockscreen=true")
            || l.contains("isKeyguardShowing=true")
            || l.contains("mKeyguardShowing=true")
    }) {
        return true;
    }
    lines
        .iter()
        .position(|l| l.starts_with("KeyguardServiceDelegate"))
        .is_some_and(|i| {
            lines
                .iter()
                .skip(i + 1)
                .take(6)
                .any(|l| *l == "showing=true")
        })
}

static STATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    // Android ≤ 13: `state=3`; Android 14+: `state=PLAYING(3)`.
    Regex::new(r"state=PlaybackState \{state=(?:[A-Z_]+\()?(\d+)\)?, position=(-?\d+)(?:.*?speed=([\d.]+))?(?:.*?updated=(\d+))?")
        .expect("valid regex")
});

#[derive(Debug, Clone, PartialEq)]
pub struct MediaSession {
    pub package: String,
    pub state: u32,
    pub media: MediaInfo,
}

/// `dumpsys media_session` → the playing session (or the first paused one).
/// `elapsed_now_ms` = `SystemClock.elapsedRealtime()` (≈ `/proc/uptime`).
pub fn parse_media_session(dump: &str, elapsed_now_ms: Option<u64>) -> Option<MediaSession> {
    #[derive(Default)]
    struct Pending {
        package: String,
        /// (state, position, speed, updated)
        playback: Option<(u32, i64, f64, Option<u64>)>,
        description: Option<String>,
        active: bool,
    }

    fn finish(p: Pending, elapsed_now_ms: Option<u64>) -> Option<MediaSession> {
        let (state, pos, speed, updated) = p.playback?;
        let desc = p.description?;
        if !p.active && state != 3 {
            return None;
        }
        let mut parts = desc
            .splitn(3, ", ")
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "null");
        let title = parts.next()?;
        let artist = parts.next().map(String::from);
        let album = parts.next().map(String::from);
        let mut position = pos.max(0) as f64;
        if state == 3
            && let (Some(now), Some(upd)) = (elapsed_now_ms, updated)
            && now > upd
        {
            position += (now - upd) as f64 * speed;
        }
        Some(MediaSession {
            package: p.package,
            state,
            media: MediaInfo {
                title: title.to_owned(),
                artist,
                album,
                source: None,
                playing: state == 3,
                position_ms: Some(position as u64),
                duration_ms: None,
            },
        })
    }

    let mut sessions: Vec<MediaSession> = Vec::new();
    let mut cur: Option<Pending> = None;
    for line in dump.lines() {
        let t = line.trim();
        if let Some(pkg) = t.strip_prefix("package=") {
            if let Some(done) = cur.take().and_then(|p| finish(p, elapsed_now_ms)) {
                sessions.push(done);
            }
            cur = Some(Pending {
                package: pkg.trim().to_owned(),
                ..Default::default()
            });
            continue;
        }
        let Some(c) = cur.as_mut() else { continue };
        if t == "active=true" {
            c.active = true;
        } else if let Some(caps) = STATE_RE.captures(t) {
            let state = caps[1].parse().unwrap_or(0);
            let pos = caps[2].parse().unwrap_or(0);
            let speed = caps
                .get(3)
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(1.0);
            let updated = caps.get(4).and_then(|m| m.as_str().parse().ok());
            c.playback = Some((state, pos, speed, updated));
        } else if let Some(rest) = t.strip_prefix("metadata:")
            && let Some(i) = rest.find("description=")
        {
            c.description = Some(rest[i + "description=".len()..].to_owned());
        }
    }
    if let Some(done) = cur.and_then(|p| finish(p, elapsed_now_ms)) {
        sessions.push(done);
    }
    sessions
        .iter()
        .find(|s| s.state == 3)
        .or_else(|| sessions.iter().find(|s| s.state == 2))
        .cloned()
}

/// `dumpsys audio` → current output route for STREAM_MUSIC.
pub fn parse_audio_output(dump: &str) -> AudioOutput {
    let mut in_music = false;
    for line in dump.lines() {
        let t = line.trim();
        if t.starts_with("- STREAM_") {
            in_music = t.starts_with("- STREAM_MUSIC");
            continue;
        }
        if in_music && let Some(dev) = t.strip_prefix("Devices:") {
            let d = dev.trim().to_ascii_lowercase();
            return if d.contains("bt_") || d.contains("ble_headset") || d.contains("bluetooth") {
                AudioOutput::Bluetooth
            } else if d.contains("headset")
                || d.contains("headphone")
                || d.contains("usb_device")
                || d.contains("line")
            {
                AudioOutput::Headphones
            } else if d.contains("speaker") {
                AudioOutput::Speaker
            } else {
                AudioOutput::Unknown
            };
        }
    }
    AudioOutput::Unknown
}

/// `dumpsys audio` → VoIP/phone call audio mode active?
pub fn parse_audio_in_call(dump: &str) -> bool {
    dump.lines().map(str::trim).any(|l| {
        let lower = l.to_ascii_lowercase();
        (lower.starts_with("mode")
            || lower.contains("mmode")
            || lower.contains("audio mode")
            || lower.contains("requested mode"))
            && !l.contains('(')
            && (l.contains("MODE_IN_CALL")
                || l.contains("MODE_IN_COMMUNICATION")
                || l.contains("MODE_CALL_SCREENING"))
    })
}

/// `dumpsys telephony.registry` → any SIM off-hook?
pub fn parse_call_offhook(dump: &str) -> bool {
    dump.lines().any(|l| l.trim().starts_with("mCallState=2"))
}

/// `cmd wifi status` / `dumpsys wifi` → `Some(Some(ssid))`, `Some(None)` when
/// Wi-Fi is off/disconnected, `None` when the output is not understood.
pub fn parse_wifi_ssid(dump: &str) -> Option<Option<String>> {
    for line in dump.lines() {
        let t = line.trim();
        let start = t
            .find("Wifi is connected to \"")
            .map(|i| i + "Wifi is connected to \"".len())
            .or_else(|| t.find("SSID: \"").map(|i| i + "SSID: \"".len()));
        if let Some(i) = start
            && let Some(len) = t[i..].find('"')
        {
            let ssid = &t[i..i + len];
            if ssid.is_empty() || ssid == "<unknown ssid>" {
                continue;
            }
            return Some(Some(ssid.to_owned()));
        }
    }
    let lower = dump.to_ascii_lowercase();
    if lower.contains("wifi is disabled")
        || lower.contains("wifi is not connected")
        || lower.contains("wi-fi is disabled")
    {
        return Some(None);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logcat_lines() {
        assert_eq!(
            parse_logcat_line(
                "I/wm_set_resumed_activity( 1580): [0,com.xingin.xhs/.index.v2.IndexActivityV2,resumeTopActivity]"
            ),
            Some(LogEvent::Resumed(Some("com.xingin.xhs".into())))
        );
        assert_eq!(
            parse_logcat_line(
                "11-27 21:00:01.123  1580  1601 I wm_resume_activity: [0,8492313,52,tv.danmaku.bili/.MainActivityV2]"
            ),
            Some(LogEvent::Resumed(Some("tv.danmaku.bili".into())))
        );
        assert_eq!(
            parse_logcat_line(
                "I/wm_on_resume_called(12345): [116823155,com.android.launcher3.uioverrides.QuickstepLauncher,RESUME_ACTIVITY,3]"
            ),
            Some(LogEvent::Resumed(None))
        );
        assert_eq!(
            parse_logcat_line("I/power_screen_state( 1580): [0,2,0,0,312]"),
            Some(LogEvent::Screen(false))
        );
        assert_eq!(
            parse_logcat_line("I/power_screen_state( 1580): [1,0,0,0,85]"),
            Some(LogEvent::Screen(true))
        );
        assert_eq!(
            parse_logcat_line("I/screen_toggled( 1580): 1"),
            Some(LogEvent::Screen(true))
        );
        assert_eq!(
            parse_logcat_line(
                "I/am_set_resumed_activity( 900): [0,com.tencent.mm/.ui.LauncherUI,resumeTopActivityInnerLocked]"
            ),
            Some(LogEvent::Resumed(Some("com.tencent.mm".into())))
        );
        assert_eq!(parse_logcat_line("--------- beginning of events"), None);
    }

    #[test]
    fn recents() {
        let d = r#"
  Recent tasks:
  * Recent #0: Task{d2b3c6 #1234 type=standard A=10213:com.tencent.mm U=0 visible=true mode=fullscreen sz=1}
    realActivity=com.tencent.mm/.ui.LauncherUI
  * Recent #1: Task{a1 #2 type=home I=com.miui.home/.launcher.Launcher U=0 visible=false sz=1}
  * Recent #2: Task{b2 #3 type=standard A=10301:com.netease.cloudmusic U=0 sz=1}
  * Recent #3: Task{c3 #4 type=standard A=10213:com.tencent.mm U=0 sz=1}
  * Recent #4: Task{d4 #5 type=standard A=10055:com.sukisu.ultra U=0 sz=1}
"#;
        assert_eq!(
            parse_recent_packages(d),
            vec![
                "com.tencent.mm",
                "com.netease.cloudmusic",
                "com.sukisu.ultra"
            ]
        );
        let old = "  realActivity=com.spotify.music/.MainActivity\n  realActivity={com.xingin.xhs/com.xingin.xhs.index.v2.IndexActivityV2}\n";
        assert_eq!(
            parse_recent_packages(old),
            vec!["com.spotify.music", "com.xingin.xhs"]
        );
    }

    #[test]
    fn resumed_activity_dump() {
        let d =
            "  ResumedActivity: ActivityRecord{2a3c u0 com.spotify.music/.MainActivity t1234}\n";
        assert_eq!(parse_resumed_package(d), Some("com.spotify.music".into()));
        let d = "    topResumedActivity=ActivityRecord{9f1 u0 com.tencent.mm/.ui.LauncherUI} t77}";
        assert_eq!(parse_resumed_package(d), Some("com.tencent.mm".into()));
        assert_eq!(parse_resumed_package("nothing"), None);
    }

    #[test]
    fn power_dump() {
        let d = "POWER MANAGER (dumpsys power)\n  mWakefulness=Asleep\n  mLastUserActivityTime=+4m12s303ms ago (42530617)\n";
        assert_eq!(parse_awake(d), Some(false));
        assert_eq!(parse_idle_secs(d), Some(252));
        let d = "  getWakefulnessLocked()=Awake\n  mLastUserActivityTime=-2s ago\n";
        assert_eq!(parse_awake(d), Some(true));
        assert_eq!(parse_idle_secs(d), Some(2));
        assert_eq!(parse_idle_secs("mLastUserActivityTime=(123)"), None);
        // Android 14+ formatUptime
        assert_eq!(
            parse_idle_secs("  mLastUserActivityTime=42530617 (252303 ms ago)\n"),
            Some(252)
        );
        assert_eq!(
            parse_idle_secs("  mLastUserActivityTime=42530617 (now)\n"),
            Some(0)
        );
        assert_eq!(
            parse_idle_secs("  mLastUserActivityTime=42530617 (in 12 ms)\n"),
            Some(0)
        );
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration_ms("+1d2h3m4s5ms"), Some(93_784_005));
        assert_eq!(parse_duration_ms("850ms"), Some(850));
        assert_eq!(parse_duration_ms("12"), None);
        assert_eq!(parse_duration_ms("x"), None);
    }

    #[test]
    fn keyguard() {
        assert!(parse_keyguard(
            "  mShowingLockscreen=true mShowingDream=false"
        ));
        assert!(parse_keyguard(
            "    KeyguardServiceDelegate\n      showing=true\n      inputRestricted=true"
        ));
        assert!(!parse_keyguard(
            "    KeyguardServiceDelegate\n      showing=false\n"
        ));
    }

    const MEDIA: &str = r#"
  Sessions Stack - have 2 sessions:
    com.netease.cloudmusic/MusicService (userId=0)
      ownerPid=1, ownerUid=2, userId=0
      package=com.netease.cloudmusic
      active=false
      state=PlaybackState {state=2, position=1000, buffered position=0, speed=0.0, updated=1000, actions=1}
      metadata: size=5, description=Old Song, Old Artist, Old Album
    com.spotify.music/spotify-media-session (userId=0)
      package=com.spotify.music
      active=true
      state=PlaybackState {state=3, position=42000, buffered position=0, speed=1.0, updated=500000, actions=2, custom actions=[], active item id=-1, error=null}
      metadata: size=11, description=夜に駆ける, YOASOBI, THE BOOK
"#;

    #[test]
    fn media_session_prefers_playing_and_extrapolates_position() {
        let s = parse_media_session(MEDIA, Some(503_000)).unwrap();
        assert_eq!(s.package, "com.spotify.music");
        assert!(s.media.playing);
        assert_eq!(s.media.title, "夜に駆ける");
        assert_eq!(s.media.artist.as_deref(), Some("YOASOBI"));
        assert_eq!(s.media.album.as_deref(), Some("THE BOOK"));
        assert_eq!(s.media.position_ms, Some(45_000));
        let paused_only = MEDIA.split("    com.spotify.music").next().unwrap();
        let p = parse_media_session(paused_only, None);
        assert!(p.is_none(), "inactive paused session is ignored");
        assert!(parse_media_session("", None).is_none());
    }

    #[test]
    fn media_session_android14_state_names() {
        let d = r#"
    com.netease.cloudmusic/MediaSessionCompat (userId=0)
      ownerPid=4242, ownerUid=10233, userId=0
      package=com.netease.cloudmusic
      active=true
      flags=3
      state=PlaybackState {state=PLAYING(3), position=61000, buffered position=0, speed=1.0, updated=900000, actions=823, custom actions=[], active item id=-1, error=null}
      metadata: size=9, description=晴天, 周杰伦, 叶惠美
    com.miui.player/MusicService (userId=0)
      package=com.miui.player
      active=true
      state=PlaybackState {state=PAUSED(2), position=1000, buffered position=0, speed=0.0, updated=100, actions=1}
      metadata: size=3, description=Old, Someone, null
"#;
        let s = parse_media_session(d, Some(902_000)).unwrap();
        assert_eq!(s.package, "com.netease.cloudmusic");
        assert!(s.media.playing);
        assert_eq!(s.media.title, "晴天");
        assert_eq!(s.media.artist.as_deref(), Some("周杰伦"));
        assert_eq!(s.media.position_ms, Some(63_000));
        let paused = d
            .split("    com.miui.player")
            .nth(1)
            .map(|t| format!("    com.miui.player{t}"))
            .unwrap();
        let p = parse_media_session(&paused, None).unwrap();
        assert!(!p.media.playing);
        assert_eq!(p.media.album, None, "`null` fields are dropped");
    }

    #[test]
    fn audio_dump() {
        let d = "- STREAM_RING:\n   Devices: speaker\n- STREAM_MUSIC:\n   Muted: false\n   Devices: bt_a2dp\n";
        assert_eq!(parse_audio_output(d), AudioOutput::Bluetooth);
        let d = "- STREAM_MUSIC:\n   Devices: wired_headset\n";
        assert_eq!(parse_audio_output(d), AudioOutput::Headphones);
        let d = "- STREAM_MUSIC:\n   Devices: speaker\n";
        assert_eq!(parse_audio_output(d), AudioOutput::Speaker);
        assert!(parse_audio_in_call("  mMode=MODE_IN_COMMUNICATION\n"));
        assert!(!parse_audio_in_call(
            "  setMode(MODE_IN_CALL) from u/pid:10/1\n  mMode=MODE_NORMAL"
        ));
        assert!(parse_call_offhook("  mCallState=2\n"));
        assert!(!parse_call_offhook("  mCallState=0\n"));
    }

    #[test]
    fn wifi() {
        assert_eq!(
            parse_wifi_ssid("Wifi is enabled\nWifi is connected to \"Neko-5G\"\n"),
            Some(Some("Neko-5G".into()))
        );
        assert_eq!(
            parse_wifi_ssid("mWifiInfo SSID: \"Corp\", BSSID: aa"),
            Some(Some("Corp".into()))
        );
        assert_eq!(
            parse_wifi_ssid("Wifi is enabled\nWifi is not connected\n"),
            Some(None)
        );
        assert_eq!(parse_wifi_ssid("Wifi is disabled"), Some(None));
        assert_eq!(parse_wifi_ssid("garbage"), None);
    }
}
