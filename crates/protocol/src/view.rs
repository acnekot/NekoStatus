//! The inferred, display-ready state pushed to web clients.

use serde::{Deserialize, Serialize};

use crate::{DeviceSnapshot, DiscordPresence, ManualOverride, MediaInfo, UnixMillis};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    #[default]
    Public,
    Friend,
}

/// Coarse presence (drives the breathing-light color).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    Online,
    Idle,
    Dnd,
    Offline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    DiscordVoice,
    InCall,
    Gaming,
    Coding,
    DeepFlow,
    Researching,
    WatchingVideo,
    Scrolling,
    LateNightScrolling,
    ListeningMusic,
    UsingApp,
    Private,
    Idle,
    Away,
    Sleeping,
    Offline,
    // Manual override kinds.
    Stealth,
    Focus,
    Custom,
}

impl ActivityKind {
    pub fn default_label(self) -> &'static str {
        use ActivityKind::*;
        match self {
            DiscordVoice => "在 Discord 语音开黑",
            InCall => "通话中",
            Gaming => "在打游戏",
            Coding => "正在写代码",
            DeepFlow => "深度心流中",
            Researching => "在查资料",
            WatchingVideo => "在看视频",
            Scrolling => "在刷手机",
            LateNightScrolling => "熬夜刷手机中",
            ListeningMusic => "在听歌",
            UsingApp => "在用电脑",
            Private => "处理私事中",
            Idle => "暂时离开",
            Away => "外出中",
            Sleeping => "睡着了",
            Offline => "离线",
            Stealth => "隐身中",
            Focus => "专注中，请勿打扰",
            Custom => "自定义状态",
        }
    }

    pub fn default_emoji(self) -> &'static str {
        use ActivityKind::*;
        match self {
            DiscordVoice => "🎧",
            InCall => "📞",
            Gaming => "🎮",
            Coding => "💻",
            DeepFlow => "🔥",
            Researching => "🔎",
            WatchingVideo => "📺",
            Scrolling => "📱",
            LateNightScrolling => "🦉",
            ListeningMusic => "🎵",
            UsingApp => "🖥️",
            Private => "🔒",
            Idle => "☕",
            Away => "🚶",
            Sleeping => "💤",
            Offline => "🌙",
            Stealth => "🫥",
            Focus => "🎯",
            Custom => "💬",
        }
    }

    /// Manual-override kinds.
    pub fn is_override(self) -> bool {
        matches!(
            self,
            ActivityKind::Stealth | ActivityKind::Focus | ActivityKind::Custom
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    pub kind: ActivityKind,
    /// Display text, e.g. "正在写代码".
    pub label: String,
    pub emoji: String,
    /// Public detail: app / game name, e.g. "VS Code", "Elden Ring".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Friend-only context, e.g. a window title or voice channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
}

impl Activity {
    pub fn of(kind: ActivityKind) -> Self {
        Self {
            kind,
            label: kind.default_label().to_owned(),
            emoji: kind.default_emoji().to_owned(),
            detail: None,
            context: None,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn maybe_detail(mut self, detail: Option<impl Into<String>>) -> Self {
        self.detail = detail.map(Into::into);
        self
    }

    pub fn maybe_context(mut self, context: Option<impl Into<String>>) -> Self {
        self.context = context.map(Into::into);
        self
    }
}

/// Why a device was chosen as primary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrimaryReason {
    /// A desktop with recent input.
    ActiveDesktop,
    /// Desktops idle (>45s) and a phone has its screen on.
    ActiveMobile,
    /// Desktop idle but visibly playing video / media with screen on.
    PassiveDesktop,
    /// Everything locked, this device is playing audio.
    MediaPlayback,
    /// Nothing active — most recently seen online device.
    MostRecent,
    /// No online device.
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NowPlaying {
    pub device_id: String,
    pub media: MediaInfo,
    /// Server time the media position was reported (for progress interpolation).
    pub reported_at: UnixMillis,
}

/// Final output of the inference engine, ready for SSE / `GET /api/v1/state`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InferredView {
    pub audience: Audience,
    pub presence: Presence,
    /// What visitors see (override-aware).
    pub activity: Activity,
    /// When `activity` began.
    pub since: UnixMillis,
    /// The real inferred activity hidden behind a manual override (friend-only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underlying: Option<Activity>,
    pub primary_device: Option<String>,
    pub primary_reason: PrimaryReason,
    pub devices: Vec<DeviceSnapshot>,
    pub now_playing: Option<NowPlaying>,
    pub discord: Option<DiscordPresence>,
    pub manual: Option<ManualOverride>,
    /// Whether "戳一戳" is accepted right now.
    pub pokeable: bool,
    pub updated_at: UnixMillis,
}
