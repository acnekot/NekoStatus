#![allow(unsafe_code)] // Win32 FFI is inherently unsafe; every call is wrapped below.

use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};

use nekostatus_agent_core::{Collector, RawApp, RawForeground, RawSnapshot, Signal, SignalSender};
use nekostatus_protocol::{AppCategory, Battery, MediaInfo, Platform, ScreenState};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, IsWindowVisible,
    WS_EX_TOOLWINDOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
};

use crate::util::{
    category_from_path, cli_agent, engine_hint, exe_id, is_launcher, is_shell_host,
    parse_netsh_ssid, unix_ms_to_filetime,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DESKTOP_SWITCHDESKTOP: u32 = 0x0100;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn foreground_hwnd() -> HWND {
    // SAFETY: no arguments; returns null when no window has focus.
    unsafe { GetForegroundWindow() }
}

fn window_title(hwnd: HWND) -> Option<String> {
    if hwnd.is_null() {
        return None;
    }
    // SAFETY: hwnd may be stale; the calls then just return 0.
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return None;
    }
    let mut buf = vec![0u16; len as usize + 1];
    // SAFETY: buffer has len+1 elements, we pass its exact capacity.
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    (n > 0).then(|| from_wide(&buf))
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: pid is a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

fn process_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: plain handle API; handle closed below.
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: buffer and length describe the same allocation.
    let ok =
        unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) };
    // SAFETY: h came from OpenProcess.
    unsafe { CloseHandle(h) };
    (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

/// The exe's `FileDescription` ("Visual Studio Code", "Google Chrome").
fn file_description(path: &str) -> Option<String> {
    let wpath = wide(path);
    let mut handle = 0u32;
    // SAFETY: wpath is NUL-terminated.
    let size = unsafe { GetFileVersionInfoSizeW(wpath.as_ptr(), &mut handle) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: data has `size` bytes.
    if unsafe { GetFileVersionInfoW(wpath.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let query = |sub: &str| -> Option<(*mut c_void, u32)> {
        let wsub = wide(sub);
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        // SAFETY: data is a valid version-info block; out pointers are valid.
        let ok = unsafe { VerQueryValueW(data.as_ptr().cast(), wsub.as_ptr(), &mut ptr, &mut len) };
        (ok != 0 && !ptr.is_null() && len > 0).then_some((ptr, len))
    };
    let (tptr, tlen) = query("\\VarFileInfo\\Translation")?;
    let mut langs = Vec::new();
    for i in 0..(tlen as usize / 4) {
        // SAFETY: the translation table is an array of (u16 lang, u16 codepage).
        let (lang, cp) = unsafe {
            let p = (tptr as *const u16).add(i * 2);
            (*p, *p.add(1))
        };
        langs.push(format!("{lang:04x}{cp:04x}"));
    }
    langs.push("040904b0".into());
    for l in langs {
        if let Some((p, len)) = query(&format!("\\StringFileInfo\\{l}\\FileDescription")) {
            // SAFETY: VerQueryValueW returned a UTF-16 string of `len` chars.
            let s = unsafe { std::slice::from_raw_parts(p as *const u16, len as usize) };
            let d = from_wide(s).trim().to_owned();
            if !d.is_empty() {
                return Some(d);
            }
        }
    }
    None
}

/// Windows that appear on the taskbar: visible, un-owned, not tool windows,
/// not cloaked (other virtual desktops / suspended UWP), with a title.
/// Returned in Z-order (front-most first).
fn taskbar_windows() -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: lparam is the &mut Vec passed to EnumWindows below, alive for the call.
        let out = unsafe { &mut *(lparam as *mut Vec<HWND>) };
        // SAFETY: plain queries on a window handle supplied by EnumWindows.
        unsafe {
            if IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
                return 1;
            }
            if (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW != 0 {
                return 1;
            }
            let mut cloaked: u32 = 0;
            let hr = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            if hr == 0 && cloaked != 0 {
                return 1;
            }
            if GetWindowTextLengthW(hwnd) <= 0 {
                return 1;
            }
        }
        out.push(hwnd);
        1
    }
    let mut out: Vec<HWND> = Vec::new();
    // SAFETY: the callback only touches `out` through lparam during this call.
    unsafe { EnumWindows(Some(collect), &mut out as *mut Vec<HWND> as LPARAM) };
    out
}

fn idle_secs() -> u64 {
    let mut lii = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: lii is properly sized.
    if unsafe { GetLastInputInfo(&mut lii) } == 0 {
        return 0;
    }
    // SAFETY: no arguments. Wrapping arithmetic handles the 49.7-day rollover.
    let now = unsafe { GetTickCount() };
    u64::from(now.wrapping_sub(lii.dwTime) / 1000)
}

fn input_desktop_locked() -> bool {
    // SAFETY: returns null when the input desktop is not ours (Winlogon/secure desktop).
    let h = unsafe { OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP) };
    if h.is_null() {
        return true;
    }
    // SAFETY: h came from OpenInputDesktop.
    unsafe { CloseDesktop(h) };
    false
}

fn battery() -> Option<Battery> {
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    // SAFETY: s is a valid out struct.
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
        return None;
    }
    // 128 = no system battery, 255 = unknown.
    if s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 || s.BatteryLifePercent > 100 {
        return None;
    }
    Some(Battery {
        percent: s.BatteryLifePercent,
        charging: s.ACLineStatus == 1,
        watts: None,
        temperature_c: None,
    })
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn ensure_winrt() {
    // SAFETY: idempotent per thread; "already initialized" errors are fine.
    let _ = unsafe {
        windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        )
    };
}

/// Current SMTC media session (whatever Windows shows in the volume flyout).
fn media() -> Option<MediaInfo> {
    ensure_winrt();
    let mgr = SessionManager::RequestAsync().ok()?.join().ok()?;
    let session = mgr.GetCurrentSession().ok()?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = props.Title().ok()?.to_string();
    if title.trim().is_empty() {
        return None;
    }
    let artist = props
        .Artist()
        .ok()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let album = props
        .AlbumTitle()
        .ok()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let playing = session
        .GetPlaybackInfo()
        .and_then(|i| i.PlaybackStatus())
        .is_ok_and(|s| s == PlaybackStatus::Playing);
    let (mut position_ms, mut duration_ms) = (None, None);
    if let Ok(tl) = session.GetTimelineProperties() {
        let pos = tl.Position().map(|t| t.Duration).unwrap_or(0);
        let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
        let mut pos_100ns = pos;
        if playing && let Ok(upd) = tl.LastUpdatedTime() {
            let elapsed = unix_ms_to_filetime(now_ms()) - upd.UniversalTime;
            if (0..36_000_000_000).contains(&elapsed) {
                pos_100ns += elapsed;
            }
        }
        if end > 0 {
            duration_ms = Some((end / 10_000) as u64);
            position_ms = Some((pos_100ns.clamp(0, end) / 10_000) as u64);
        }
    }
    let source = session.SourceAppUserModelId().ok().map(|s| {
        let s = s.to_string();
        let tail = s.rsplit(['\\', '!']).next().unwrap_or(&s).to_owned();
        let tail = tail.strip_suffix(".exe").unwrap_or(&tail).to_owned();
        match tail.to_lowercase().as_str() {
            "spotify" | "spotifyab.spotifymusic_zpdnekdrzrea0" => "Spotify".to_owned(),
            "cloudmusic" => "网易云音乐".to_owned(),
            "qqmusic" => "QQ音乐".to_owned(),
            "chrome" => "Chrome".to_owned(),
            "msedge" => "Edge".to_owned(),
            "firefox" | "308046b0af4a39cb" => "Firefox".to_owned(),
            "microsoft.zunemusic_8wekyb3d8bbwe" => "媒体播放器".to_owned(),
            _ => tail,
        }
    });
    Some(MediaInfo {
        title,
        artist,
        album,
        source,
        playing,
        position_ms,
        duration_ms,
    })
}

fn netsh_ssid() -> Option<Option<String>> {
    let out = Command::new("netsh")
        .args(["wlan", "show", "interfaces"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None; // WLAN service absent (wired desktop).
    }
    parse_netsh_ssid(&String::from_utf8_lossy(&out.stdout))
}

#[derive(Default)]
pub struct WindowsCollector {
    descriptions: HashMap<String, Option<String>>,
    game_hints: HashMap<String, Option<AppCategory>>,
    wifi_cache: Option<(Instant, Option<Option<String>>)>,
}

impl WindowsCollector {
    pub fn new() -> Self {
        Self::default()
    }

    fn foreground(&mut self) -> Option<RawForeground> {
        self.describe(foreground_hwnd())
    }

    /// Category hint for an executable: launcher dirs, then engine files
    /// next to it. Cached per path (directory listing happens once).
    fn game_hint(&mut self, path: &str, app_id: &str) -> Option<AppCategory> {
        if is_launcher(app_id) {
            return None;
        }
        if let Some(c) = category_from_path(path) {
            return Some(c);
        }
        *self.game_hints.entry(path.to_owned()).or_insert_with(|| {
            let dir = std::path::Path::new(path).parent()?;
            let files: Vec<String> = std::fs::read_dir(dir)
                .ok()?
                .flatten()
                .take(4000)
                .map(|e| e.file_name().to_string_lossy().to_lowercase())
                .collect();
            engine_hint(path, &files)
        })
    }

    /// App info for any top-level window.
    fn describe(&mut self, hwnd: HWND) -> Option<RawForeground> {
        if hwnd.is_null() {
            return None;
        }
        let path = process_path(window_pid(hwnd))?;
        let (app_id, stem) = exe_id(&path);
        let title = window_title(hwnd);
        let name = match app_id.as_str() {
            // UWP host: the window title is the app's name.
            "applicationframehost" => title.clone().unwrap_or_else(|| "Windows 应用".into()),
            _ => self
                .descriptions
                .entry(path.clone())
                .or_insert_with(|| file_description(&path))
                .clone()
                .unwrap_or(stem),
        };
        if let Some((id, label)) = cli_agent(&app_id, title.as_deref()) {
            let mut raw = RawForeground::new(id.to_owned(), label.to_owned());
            raw.title = title;
            raw.category_hint = Some(AppCategory::Coding);
            return Some(raw);
        }
        let mut raw = RawForeground::new(app_id, name);
        raw.title = title;
        raw.category_hint = self.game_hint(&path, &raw.app_id);
        Some(raw)
    }

    /// Taskbar apps, front-most first, with the focused one flagged.
    fn open_apps(&mut self) -> Vec<RawApp> {
        let focused = foreground_hwnd();
        let mut out = Vec::new();
        for hwnd in taskbar_windows() {
            let Some(app) = self.describe(hwnd) else {
                continue;
            };
            if is_shell_host(&app.app_id)
                || (app.app_id == "explorer" && app.title.as_deref() == Some("Program Manager"))
            {
                continue;
            }
            out.push(RawApp {
                app,
                focused: hwnd == focused,
            });
            if out.len() >= 24 {
                break;
            }
        }
        out
    }

    fn wifi(&mut self) -> Option<Option<String>> {
        if let Some((t, v)) = &self.wifi_cache
            && t.elapsed() < Duration::from_secs(120)
        {
            return v.clone();
        }
        let v = netsh_ssid();
        self.wifi_cache = Some((Instant::now(), v.clone()));
        v
    }
}

fn watcher(signals: SignalSender) {
    let mut last_key: Option<(usize, u32, Option<String>)> = None;
    let mut last_locked = false;
    let mut last_track: Option<(String, bool)> = None;
    let mut tick: u64 = 0;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        tick += 1;
        let locked = input_desktop_locked();
        if locked != last_locked {
            last_locked = locked;
            if signals.send(Signal::Urgent).is_err() {
                return;
            }
            continue;
        }
        let hwnd = foreground_hwnd();
        let key = (hwnd as usize, window_pid(hwnd), window_title(hwnd));
        if last_key.as_ref() != Some(&key) {
            let first = last_key.is_none();
            last_key = Some(key);
            if !first && signals.send(Signal::Changed).is_err() {
                return;
            }
        }
        if tick.is_multiple_of(4) {
            let track = media().map(|m| (m.title, m.playing));
            if track != last_track {
                last_track = track;
                if signals.send(Signal::Changed).is_err() {
                    return;
                }
            }
        }
    }
}

impl Collector for WindowsCollector {
    fn platform(&self) -> Platform {
        Platform::Windows
    }

    fn device_name(&self) -> String {
        std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".into())
    }

    fn start(&mut self, signals: SignalSender) -> anyhow::Result<()> {
        std::thread::Builder::new()
            .name("win-watcher".into())
            .spawn(move || watcher(signals))?;
        Ok(())
    }

    fn sample(&mut self) -> RawSnapshot {
        let foreground = self.foreground();
        let locked =
            input_desktop_locked() || foreground.as_ref().is_some_and(|f| f.app_id == "lockapp");
        RawSnapshot {
            foreground: if locked { None } else { foreground },
            screen: if locked {
                ScreenState::Locked
            } else {
                ScreenState::On
            },
            idle_secs: idle_secs(),
            battery: battery(),
            media: media(),
            audio: None,
            wifi: self.wifi(),
            load_avg: None,
            apps: if locked { Vec::new() } else { self.open_apps() },
        }
    }
}
