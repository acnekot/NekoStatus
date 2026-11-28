//! Android (root) collector.
//!
//! Power model:
//! * One long-lived `logcat -b events` child, **blocked** on read — app
//!   switches and screen on/off arrive as events, nothing is polled.
//! * `dumpsys power | media_session | audio | telephony.registry` and
//!   `cmd wifi status` run **only when a heartbeat is about to be sent**.
//! * Screen off ⇒ one full sample (to catch background music), then
//!   keepalives reuse the cached state and only re-read `/sys` battery files.
//! * The foreground package is always re-read from `dumpsys activity` when a
//!   heartbeat is built — logcat is only the trigger. If a ROM emits no
//!   app-switch events at all, a 3 s screen-on check takes over; media is
//!   polled every 5 s (15 s with the screen off).

pub mod games;
pub mod labels;
pub mod parse;

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nekostatus_agent_core::{Collector, RawApp, RawForeground, RawSnapshot, Signal, SignalSender};
use nekostatus_protocol::{AppCategory, AudioState, Battery, Platform, ScreenState};

use parse::LogEvent;

fn sh(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn dumpsys(service: &str, extra: &[&str]) -> Option<String> {
    let mut args = vec![service];
    args.extend_from_slice(extra);
    sh("dumpsys", &args)
}

fn getprop(name: &str) -> Option<String> {
    sh("getprop", &[name])
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// `SystemClock.elapsedRealtime()` equivalent.
fn elapsed_ms() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/uptime").ok()?;
    let secs: f64 = s.split_whitespace().next()?.parse().ok()?;
    Some((secs * 1000.0) as u64)
}

fn read_trim(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_owned())
}

fn battery_dir() -> Option<PathBuf> {
    let base = Path::new("/sys/class/power_supply");
    let direct = base.join("battery");
    if direct.join("capacity").exists() {
        return Some(direct);
    }
    std::fs::read_dir(base)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            read_trim(&p.join("type")).as_deref() == Some("Battery") && p.join("capacity").exists()
        })
}

/// Read battery straight from sysfs (cheap, no binder calls).
pub fn read_battery(dir: &Path) -> Option<Battery> {
    let percent: u8 = read_trim(&dir.join("capacity"))?
        .parse::<u16>()
        .ok()?
        .min(100) as u8;
    let status = read_trim(&dir.join("status")).unwrap_or_default();
    let charging = matches!(status.as_str(), "Charging" | "Full");
    let num = |f: &str| read_trim(&dir.join(f)).and_then(|s| s.parse::<f64>().ok());
    let watts = match (num("current_now"), num("voltage_now")) {
        (Some(i), Some(v)) if charging && i != 0.0 && v > 0.0 => {
            // Most kernels report µA, some mA.
            let i_ua = if i.abs() < 20_000.0 {
                i.abs() * 1000.0
            } else {
                i.abs()
            };
            let w = i_ua * v / 1e12;
            (0.1..200.0)
                .contains(&w)
                .then_some(((w * 10.0).round() / 10.0) as f32)
        }
        _ => None,
    };
    let temperature_c = num("temp")
        .map(|t| (t / 10.0) as f32)
        .filter(|t| (-20.0..90.0).contains(t));
    Some(Battery {
        percent,
        charging,
        watts,
        temperature_c,
    })
}

#[derive(Default)]
struct Shared {
    screen_on: AtomicBool,
    /// Take a full sample on the next call (screen just changed).
    need_full: AtomicBool,
    package: Mutex<Option<String>>,
    /// Activity resumed but the event carried no package — resolve lazily.
    package_unknown: AtomicBool,
    screen_off_at: Mutex<Option<Instant>>,
    /// App-switch events seen from logcat since start.
    resume_events: AtomicU64,
}

/// Package of the resumed activity, straight from ActivityManager.
fn resumed_package() -> Option<String> {
    dumpsys("activity", &["activities"])
        .as_deref()
        .and_then(parse::parse_resumed_package)
}

pub struct AndroidCollector {
    shared: Arc<Shared>,
    battery_dir: Option<PathBuf>,
    cached: RawSnapshot,
    wifi_cache: Option<(Instant, Option<Option<String>>)>,
    /// package → is a game (publisher list or engine found inside the APK).
    games: HashMap<String, bool>,
    recents_cache: Option<(Instant, Vec<String>)>,
}

/// Is this package a game? Publisher prefix, else scan its APK(s) once.
pub fn detect_game(package: &str) -> bool {
    if games::is_publisher_game(package) {
        return true;
    }
    let paths = sh("cmd", &["package", "path", package])
        .or_else(|| sh("pm", &["path", package]))
        .map(|o| games::parse_pm_path(&o))
        .unwrap_or_default();
    games::apks_contain_engine(&paths)
}

impl Default for AndroidCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl AndroidCollector {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared::default()),
            battery_dir: battery_dir(),
            cached: RawSnapshot::default(),
            wifi_cache: None,
            games: HashMap::new(),
            recents_cache: None,
        }
    }

    fn raw_app(&mut self, pkg: &str) -> RawForeground {
        let is_game = *self
            .games
            .entry(pkg.to_owned())
            .or_insert_with(|| detect_game(pkg));
        let mut f = RawForeground::new(pkg, labels::label_for(pkg));
        if is_game {
            f.category_hint = Some(AppCategory::Game);
        }
        f
    }

    /// Recent tasks (cached 20 s), focused app first.
    fn recent_apps(&mut self, focused: Option<&str>) -> Vec<RawApp> {
        let fresh = self
            .recents_cache
            .as_ref()
            .is_some_and(|(t, _)| t.elapsed() < Duration::from_secs(20));
        if !fresh {
            let list = dumpsys("activity", &["recents"])
                .map(|d| parse::parse_recent_packages(&d))
                .unwrap_or_default();
            self.recents_cache = Some((Instant::now(), list));
        }
        let mut pkgs: Vec<String> = self
            .recents_cache
            .as_ref()
            .map(|(_, l)| l.clone())
            .unwrap_or_default();
        if let Some(f) = focused {
            pkgs.retain(|p| p != f);
            if !parse::is_system_package(f) {
                pkgs.insert(0, f.to_owned());
            }
        }
        pkgs.truncate(10);
        pkgs.iter()
            .map(|p| RawApp {
                app: self.raw_app(p),
                focused: Some(p.as_str()) == focused,
            })
            .collect()
    }

    /// Screen on: ask ActivityManager (source of truth). Screen off / dumpsys
    /// failure: fall back to the last known package.
    fn current_package(&self, screen_on: bool) -> Option<String> {
        self.shared.package_unknown.store(false, Ordering::Relaxed);
        if screen_on && let Some(p) = resumed_package() {
            *self.shared.package.lock().expect("lock") = Some(p);
        }
        self.shared.package.lock().expect("lock").clone()
    }

    fn wifi(&mut self) -> Option<Option<String>> {
        if let Some((t, v)) = &self.wifi_cache
            && t.elapsed() < Duration::from_secs(120)
        {
            return v.clone();
        }
        let v = sh("cmd", &["wifi", "status"])
            .as_deref()
            .and_then(parse::parse_wifi_ssid)
            .or_else(|| {
                dumpsys("wifi", &[])
                    .as_deref()
                    .and_then(parse::parse_wifi_ssid)
            });
        self.wifi_cache = Some((Instant::now(), v.clone()));
        v
    }

    fn full_sample(&mut self, screen_on: bool) -> RawSnapshot {
        let pkg = self.current_package(screen_on);
        let foreground = pkg.as_deref().map(|p| self.raw_app(p));
        let apps = if screen_on {
            self.recent_apps(pkg.as_deref())
        } else {
            self.cached.apps.clone()
        };
        let power = dumpsys("power", &[]).unwrap_or_default();
        let screen = if !screen_on {
            ScreenState::Off
        } else if dumpsys("window", &["policy"])
            .as_deref()
            .is_some_and(parse::parse_keyguard)
        {
            ScreenState::Locked
        } else {
            ScreenState::On
        };
        let idle_secs = if screen_on {
            parse::parse_idle_secs(&power).unwrap_or(0)
        } else {
            self.off_secs()
        };
        let media = dumpsys("media_session", &[])
            .as_deref()
            .and_then(|d| parse::parse_media_session(d, elapsed_ms()))
            .map(|s| {
                let mut m = s.media;
                m.source = Some(labels::label_for(&s.package));
                m
            });
        let audio_dump = dumpsys("audio", &[]).unwrap_or_default();
        let in_call = parse::parse_audio_in_call(&audio_dump)
            || dumpsys("telephony.registry", &[])
                .as_deref()
                .is_some_and(parse::parse_call_offhook);
        let audio = Some(AudioState {
            output: parse::parse_audio_output(&audio_dump),
            in_call,
        });
        RawSnapshot {
            foreground,
            screen,
            idle_secs,
            battery: self.battery_dir.as_deref().and_then(read_battery),
            media,
            audio,
            wifi: self.wifi(),
            load_avg: None,
            apps,
        }
    }

    fn off_secs(&self) -> u64 {
        self.shared
            .screen_off_at
            .lock()
            .expect("lock")
            .map_or(0, |t| t.elapsed().as_secs())
    }
}

fn spawn_logcat(shared: Arc<Shared>, signals: SignalSender) {
    std::thread::Builder::new()
        .name("logcat-events".into())
        .spawn(move || {
            let mut filters: Vec<String> = parse::LOGCAT_TAGS
                .iter()
                .map(|t| format!("{t}:I"))
                .collect();
            filters.push("*:S".into());
            loop {
                let child = Command::new("logcat")
                    .args(["-b", "events", "-v", "brief", "-T", "1"])
                    .args(&filters)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn();
                let mut child = match child {
                    Ok(c) => c,
                    Err(e) => {
                        tracing::error!("cannot start logcat: {e}");
                        std::thread::sleep(Duration::from_secs(10));
                        continue;
                    }
                };
                let stdout = child.stdout.take().expect("piped");
                // Blocking read: the thread sleeps in the kernel until an event arrives.
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    match parse::parse_logcat_line(&line) {
                        Some(LogEvent::Screen(on)) => {
                            let was = shared.screen_on.swap(on, Ordering::Relaxed);
                            if was != on {
                                *shared.screen_off_at.lock().expect("lock") =
                                    (!on).then(Instant::now);
                                shared.need_full.store(true, Ordering::Relaxed);
                                if signals.send(Signal::Urgent).is_err() {
                                    return;
                                }
                            }
                        }
                        Some(LogEvent::Resumed(pkg)) => {
                            if shared.resume_events.fetch_add(1, Ordering::Relaxed) == 0 {
                                tracing::info!("logcat app-switch events are working");
                            }
                            match pkg {
                                Some(p) => *shared.package.lock().expect("lock") = Some(p),
                                None => shared.package_unknown.store(true, Ordering::Relaxed),
                            }
                            if signals.send(Signal::Changed).is_err() {
                                return;
                            }
                        }
                        None => {}
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
                tracing::warn!("logcat exited; restarting in 3 s");
                std::thread::sleep(Duration::from_secs(3));
            }
        })
        .expect("spawn logcat thread");
}

/// Light polling that logcat can't replace:
/// * the resumed package every 3 s while the screen is on (5 s once logcat
///   proves it delivers app-switch events — some ROMs only emit them for
///   part of the apps);
/// * the media session every 5 s (screen on) / 15 s (screen off), so track
///   changes and play/pause show up without waiting for the keepalive.
fn spawn_fallback(shared: Arc<Shared>, signals: SignalSender) {
    std::thread::Builder::new()
        .name("fg-watch".into())
        .spawn(move || {
            let mut last_track: Option<(String, bool)> = None;
            let mut tick: u64 = 0;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                tick += 1;
                let screen_on = shared.screen_on.load(Ordering::Relaxed);
                let events_ok = shared.resume_events.load(Ordering::Relaxed) > 0;
                let fg_every = if events_ok { 5 } else { 3 };
                let mut changed = false;
                if screen_on
                    && tick.is_multiple_of(fg_every)
                    && let Some(now) = resumed_package()
                {
                    let mut cur = shared.package.lock().expect("lock");
                    if cur.as_deref() != Some(now.as_str()) {
                        *cur = Some(now);
                        changed = true;
                    }
                }
                let media_every = if screen_on { 5 } else { 15 };
                if tick.is_multiple_of(media_every) {
                    let track = dumpsys("media_session", &[])
                        .as_deref()
                        .and_then(|d| parse::parse_media_session(d, elapsed_ms()))
                        .map(|m| (m.media.title, m.media.playing));
                    if track != last_track {
                        let first = tick == media_every;
                        last_track = track;
                        if !first {
                            // Screen off: force a real sample instead of the cache.
                            shared.need_full.store(true, Ordering::Relaxed);
                            changed = true;
                        }
                    }
                }
                if changed && signals.send(Signal::Changed).is_err() {
                    return;
                }
            }
        })
        .expect("spawn fg-watch thread");
}

/// Human-readable self check for `nekostatus-agent diag` / the WebUI.
pub fn diagnose() -> String {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    let mut o = String::new();
    let p = |k: &str| getprop(k).unwrap_or_else(|| "-".into());
    let _ = writeln!(o, "== device");
    let _ = writeln!(
        o,
        "model     {} / {}",
        p("ro.product.marketname"),
        p("ro.product.model")
    );
    let _ = writeln!(
        o,
        "android   {} (sdk {})  rom {}",
        p("ro.build.version.release"),
        p("ro.build.version.sdk"),
        p("ro.mi.os.version.name")
    );

    let _ = writeln!(o, "\n== logcat events (last 2000 lines)");
    let ev = sh(
        "logcat",
        &["-b", "events", "-d", "-t", "2000", "-v", "brief"],
    )
    .unwrap_or_default();
    let mut tags: BTreeMap<String, usize> = BTreeMap::new();
    for line in ev.lines() {
        if let Some(tag) = line.get(2..).and_then(|r| r.split('(').next()) {
            let t = tag.trim();
            let lower = t.to_ascii_lowercase();
            if [
                "resum",
                "focus",
                "screen",
                "wake",
                "activity_launch",
                "top_resumed",
            ]
            .iter()
            .any(|k| lower.contains(k))
            {
                *tags.entry(t.to_owned()).or_default() += 1;
            }
        }
    }
    if tags.is_empty() {
        let _ = writeln!(
            o,
            "no app/screen related tags found ({} lines read)",
            ev.lines().count()
        );
    }
    for (t, n) in &tags {
        let known = if parse::LOGCAT_TAGS.contains(&t.as_str()) {
            "✓ subscribed"
        } else {
            ""
        };
        let _ = writeln!(o, "  {t:<36} {n:>4}  {known}");
    }
    let recent: Vec<&str> = ev
        .lines()
        .filter(|l| parse::parse_logcat_line(l).is_some())
        .collect();
    for l in recent.iter().rev().take(4).rev() {
        let _ = writeln!(
            o,
            "  > {}  ⇒ {:?}",
            l.chars().take(140).collect::<String>(),
            parse::parse_logcat_line(l)
        );
    }

    let _ = writeln!(o, "\n== foreground");
    let act = dumpsys("activity", &["activities"]).unwrap_or_default();
    for l in act
        .lines()
        .filter(|l| l.contains("ResumedActivity"))
        .take(3)
    {
        let _ = writeln!(o, "  {}", l.trim().chars().take(160).collect::<String>());
    }
    let pkg = parse::parse_resumed_package(&act);
    let _ = writeln!(
        o,
        "parsed    {:?} → {:?}",
        pkg,
        pkg.as_deref().map(labels::label_for)
    );
    if let Some(p) = pkg.as_deref() {
        let _ = writeln!(
            o,
            "game      {} (publisher list: {})",
            detect_game(p),
            games::is_publisher_game(p)
        );
    }
    let recents = dumpsys("activity", &["recents"])
        .map(|d| parse::parse_recent_packages(&d))
        .unwrap_or_default();
    let _ = writeln!(
        o,
        "recents   {:?}",
        recents.iter().take(8).collect::<Vec<_>>()
    );

    let _ = writeln!(o, "\n== power");
    let power = dumpsys("power", &[]).unwrap_or_default();
    for l in power
        .lines()
        .filter(|l| l.contains("mWakefulness=") || l.contains("mLastUserActivityTime="))
        .take(3)
    {
        let _ = writeln!(o, "  {}", l.trim());
    }
    let _ = writeln!(
        o,
        "parsed    awake={:?} idle_secs={:?}",
        parse::parse_awake(&power),
        parse::parse_idle_secs(&power)
    );
    let kg = dumpsys("window", &["policy"])
        .as_deref()
        .is_some_and(parse::parse_keyguard);
    let _ = writeln!(o, "keyguard  {kg}");

    let _ = writeln!(o, "\n== media / audio / network / battery");
    let media_dump = dumpsys("media_session", &[]).unwrap_or_default();
    for l in media_dump
        .lines()
        .map(str::trim)
        .filter(|l| {
            l.starts_with("package=")
                || l.starts_with("active=")
                || l.starts_with("state=PlaybackState")
                || l.starts_with("metadata:")
        })
        .take(12)
    {
        let _ = writeln!(o, "  {}", l.chars().take(150).collect::<String>());
    }
    let media = parse::parse_media_session(&media_dump, elapsed_ms());
    let _ = writeln!(
        o,
        "media     {:?}",
        media.map(|m| (m.package, m.media.title, m.media.playing))
    );
    let audio = dumpsys("audio", &[]).unwrap_or_default();
    let _ = writeln!(
        o,
        "audio     output={:?} in_call={}",
        parse::parse_audio_output(&audio),
        parse::parse_audio_in_call(&audio)
    );
    let wifi = sh("cmd", &["wifi", "status"])
        .as_deref()
        .and_then(parse::parse_wifi_ssid);
    let wifi = match wifi {
        Some(Some(_)) => "connected (SSID hidden)".to_owned(),
        Some(None) => "not connected".to_owned(),
        None => "unknown".to_owned(),
    };
    let _ = writeln!(o, "wifi      {wifi}");
    let _ = writeln!(
        o,
        "battery   {:?}",
        battery_dir().as_deref().and_then(read_battery)
    );
    o
}

impl Collector for AndroidCollector {
    fn platform(&self) -> Platform {
        Platform::Android
    }

    fn device_name(&self) -> String {
        getprop("ro.product.marketname")
            .or_else(|| getprop("ro.product.model"))
            .unwrap_or_else(|| "Android".into())
    }

    fn start(&mut self, signals: SignalSender) -> anyhow::Result<()> {
        let awake = dumpsys("power", &[])
            .as_deref()
            .and_then(parse::parse_awake)
            .unwrap_or(true);
        self.shared.screen_on.store(awake, Ordering::Relaxed);
        if !awake {
            *self.shared.screen_off_at.lock().expect("lock") = Some(Instant::now());
        }
        self.shared.need_full.store(true, Ordering::Relaxed);
        self.shared.package_unknown.store(true, Ordering::Relaxed);
        spawn_logcat(self.shared.clone(), signals.clone());
        spawn_fallback(self.shared.clone(), signals);
        Ok(())
    }

    fn sample(&mut self) -> RawSnapshot {
        let screen_on = self.shared.screen_on.load(Ordering::Relaxed);
        let need_full = self.shared.need_full.swap(false, Ordering::Relaxed);
        if screen_on || need_full {
            self.cached = self.full_sample(screen_on);
            return self.cached.clone();
        }
        // Screen off: zero dumpsys. Only sysfs battery + elapsed idle.
        let mut s = self.cached.clone();
        s.screen = ScreenState::Off;
        s.idle_secs = self.off_secs();
        if let Some(b) = self.battery_dir.as_deref().and_then(read_battery) {
            s.battery = Some(b);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sysfs_battery() {
        let dir = std::env::temp_dir().join(format!("neko-bat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (f, v) in [
            ("capacity", "64\n"),
            ("status", "Charging\n"),
            ("current_now", "-2500000\n"),
            ("voltage_now", "4200000\n"),
            ("temp", "315\n"),
        ] {
            std::fs::write(dir.join(f), v).unwrap();
        }
        let b = read_battery(&dir).unwrap();
        assert_eq!(b.percent, 64);
        assert!(b.charging);
        assert_eq!(b.watts, Some(10.5));
        assert_eq!(b.temperature_c, Some(31.5));
        std::fs::write(dir.join("status"), "Discharging").unwrap();
        assert_eq!(read_battery(&dir).unwrap().watts, None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
