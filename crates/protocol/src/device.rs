//! Device-side state: what an agent reports in each heartbeat.

use serde::{Deserialize, Serialize};

use crate::UnixMillis;
use crate::text::truncate_chars;

/// Upper bound for free-text fields (titles, track names...). Enforced by
/// [`Heartbeat::clamp_lengths`] on the server.
pub const MAX_TEXT_LEN: usize = 256;
/// Upper bound for identifier-like fields (app ids, device names...).
pub const MAX_NAME_LEN: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Macos,
    Linux,
    Windows,
    Android,
    Ios,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceClass {
    Desktop,
    Mobile,
}

impl Platform {
    pub fn class(self) -> DeviceClass {
        match self {
            Platform::Android | Platform::Ios => DeviceClass::Mobile,
            _ => DeviceClass::Desktop,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenState {
    /// Screen on and unlocked.
    #[default]
    On,
    /// Screen on (or off) but the session is locked.
    Locked,
    /// Display asleep / phone screen off.
    Off,
}

/// Coarse category of the foreground app. Agents may hint it (from privacy
/// allow rules); otherwise `inference::classify` derives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppCategory {
    Coding,
    Terminal,
    Browser,
    Video,
    Music,
    Game,
    Chat,
    Social,
    Office,
    Design,
    Reading,
    System,
    /// Hit a privacy blacklist rule; everything identifying was dropped.
    Private,
    Other,
}

/// The foreground application **after** on-device sanitization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForegroundApp {
    /// Bundle id / WM class / Android package. `"private"` for blacklisted apps.
    pub app_id: String,
    /// Human-readable name.
    pub app_name: String,
    /// Window title — only present when the app is on the allow list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<AppCategory>,
    /// True when a privacy blacklist rule matched ("处理私事中").
    #[serde(default)]
    pub private: bool,
}

impl ForegroundApp {
    pub const PRIVATE_ID: &'static str = "private";

    pub fn new(app_id: impl Into<String>, app_name: impl Into<String>) -> Self {
        Self {
            app_id: app_id.into(),
            app_name: app_name.into(),
            title: None,
            category: None,
            private: false,
        }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_category(mut self, category: AppCategory) -> Self {
        self.category = Some(category);
        self
    }

    /// The placeholder that replaces any blacklisted app.
    pub fn private_placeholder() -> Self {
        Self {
            app_id: Self::PRIVATE_ID.into(),
            app_name: "私事".into(),
            title: None,
            category: Some(AppCategory::Private),
            private: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Battery {
    /// 0–100.
    pub percent: u8,
    pub charging: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watts: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_c: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaInfo {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// Player app, e.g. "Spotify", "Apple Music", "网易云音乐".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub playing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioOutput {
    Speaker,
    Headphones,
    Bluetooth,
    #[default]
    Unknown,
}

impl AudioOutput {
    pub fn is_personal(self) -> bool {
        matches!(self, AudioOutput::Headphones | AudioOutput::Bluetooth)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AudioState {
    #[serde(default)]
    pub output: AudioOutput,
    /// Phone call / VoIP call in progress.
    #[serde(default)]
    pub in_call: bool,
}

/// Coarse location derived **on device** from the Wi-Fi SSID. The SSID itself
/// never leaves the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkZone {
    Home,
    Work,
    Away,
    #[default]
    Unknown,
}

/// Everything a device knows about itself at one instant.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DeviceState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground: Option<ForegroundApp>,
    #[serde(default)]
    pub screen: ScreenState,
    /// Seconds since last keyboard/mouse/touch input.
    #[serde(default)]
    pub idle_secs: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery: Option<Battery>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<MediaInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<AudioState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<NetworkZone>,
    /// 1-minute load average (Linux/macOS), purely informational.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_avg: Option<f32>,
    /// Apps in use on this device: open taskbar windows (desktop) or recent
    /// tasks (phone). Sanitized like `foreground`; blacklisted ones are
    /// collapsed into a single private entry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<OpenApp>,
}

/// Upper bound for [`DeviceState::apps`].
pub const MAX_OPEN_APPS: usize = 16;

/// One entry of a device's app list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenApp {
    #[serde(flatten)]
    pub app: ForegroundApp,
    /// The app currently in front.
    #[serde(default)]
    pub focused: bool,
}

impl DeviceState {
    pub fn media_playing(&self) -> bool {
        self.media.as_ref().is_some_and(|m| m.playing)
    }

    pub fn in_call(&self) -> bool {
        self.audio.is_some_and(|a| a.in_call)
    }

    pub fn charging(&self) -> bool {
        self.battery.as_ref().is_some_and(|b| b.charging)
    }
}

/// `POST /api/v1/heartbeat` body. The device is identified by its Bearer
/// token, so no device id is carried here. State fields are flattened so a
/// curl payload stays small.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Heartbeat {
    pub platform: Platform,
    /// Device clock when the heartbeat was produced. Informational only — the
    /// server stamps `last_seen` with its own clock.
    pub sent_at: UnixMillis,
    #[serde(default)]
    pub seq: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_version: Option<String>,
    #[serde(flatten)]
    pub state: DeviceState,
}

impl Heartbeat {
    /// Defensive server-side truncation of every free-text field.
    pub fn clamp_lengths(&mut self) {
        if let Some(n) = self.device_name.as_mut() {
            truncate_chars(n, MAX_NAME_LEN);
        }
        if let Some(v) = self.agent_version.as_mut() {
            truncate_chars(v, MAX_NAME_LEN);
        }
        if let Some(fg) = self.state.foreground.as_mut() {
            truncate_chars(&mut fg.app_id, MAX_NAME_LEN);
            truncate_chars(&mut fg.app_name, MAX_NAME_LEN);
            if let Some(t) = fg.title.as_mut() {
                truncate_chars(t, MAX_TEXT_LEN);
            }
        }
        if let Some(m) = self.state.media.as_mut() {
            truncate_chars(&mut m.title, MAX_TEXT_LEN);
            for s in [&mut m.artist, &mut m.album, &mut m.source]
                .into_iter()
                .flatten()
            {
                truncate_chars(s, MAX_TEXT_LEN);
            }
        }
        if let Some(b) = self.state.battery.as_mut() {
            b.percent = b.percent.min(100);
        }
        self.state.apps.truncate(MAX_OPEN_APPS);
        for a in &mut self.state.apps {
            truncate_chars(&mut a.app.app_id, MAX_NAME_LEN);
            truncate_chars(&mut a.app.app_name, MAX_NAME_LEN);
            if let Some(t) = a.app.title.as_mut() {
                truncate_chars(t, MAX_TEXT_LEN);
            }
        }
    }
}

/// Server-side view of one device: identity + latest state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceSnapshot {
    pub id: String,
    pub name: String,
    pub platform: Platform,
    /// Server clock at the last accepted heartbeat.
    pub last_seen: UnixMillis,
    /// Filled in by inference: heartbeat within the offline threshold.
    #[serde(default)]
    pub online: bool,
    /// Filled in by inference: this device won arbitration.
    #[serde(default)]
    pub primary: bool,
    #[serde(flatten)]
    pub state: DeviceState,
}

impl DeviceSnapshot {
    pub fn class(&self) -> DeviceClass {
        self.platform.class()
    }
}
