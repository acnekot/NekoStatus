//! Android (root) collector.
//!
//! Power model:
//! * One long-lived `logcat -b events` child, **blocked** on read — app
//!   switches and screen on/off arrive as events, nothing is polled.
//! * `dumpsys power | media_session | audio | telephony.registry` and
//!   `cmd wifi status` run **only when a heartbeat is about to be sent**.
//! * Screen off ⇒ one full sample (to catch background music), then
//!   keepalives reuse the cached state and only re-read `/sys` battery files.

pub mod labels;
pub mod parse;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nekostatus_agent_core::{Collector, RawForeground, RawSnapshot, Signal, SignalSender};
use nekostatus_protocol::{AudioState, Battery, Platform, ScreenState};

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
}

pub struct AndroidCollector {
    shared: Arc<Shared>,
    battery_dir: Option<PathBuf>,
    cached: RawSnapshot,
    wifi_cache: Option<(Instant, Option<Option<String>>)>,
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
        }
    }

    fn current_package(&self) -> Option<String> {
        let stale = self.shared.package_unknown.swap(false, Ordering::Relaxed)
            || self.shared.package.lock().expect("lock").is_none();
        if stale
            && let Some(p) = dumpsys("activity", &["activities"])
                .as_deref()
                .and_then(parse::parse_resumed_package)
        {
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
        let foreground = self
            .current_package()
            .map(|pkg| RawForeground::new(pkg.clone(), labels::label_for(&pkg)));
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
        spawn_logcat(self.shared.clone(), signals);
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
