//! Discord presence as observed by the optional gateway bot.

use serde::{Deserialize, Serialize};

use crate::UnixMillis;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscordStatus {
    Online,
    Idle,
    Dnd,
    #[default]
    Offline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscordActivityKind {
    Playing,
    Streaming,
    Listening,
    Watching,
    Custom,
    Competing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscordActivity {
    pub kind: DiscordActivityKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<UnixMillis>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DiscordVoice {
    /// Channel name — friend-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// Guild name — friend-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild: Option<String>,
    #[serde(default)]
    pub self_mute: bool,
    #[serde(default)]
    pub self_deaf: bool,
    #[serde(default)]
    pub streaming: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DiscordPresence {
    pub status: DiscordStatus,
    #[serde(default)]
    pub activities: Vec<DiscordActivity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<DiscordVoice>,
    pub updated_at: UnixMillis,
}

impl DiscordPresence {
    /// In a voice channel and not appearing offline.
    pub fn in_voice(&self) -> bool {
        self.voice.is_some() && self.status != DiscordStatus::Offline
    }

    /// The first "Playing" / "Competing" activity, i.e. a game.
    pub fn game(&self) -> Option<&DiscordActivity> {
        if self.status == DiscordStatus::Offline {
            return None;
        }
        self.activities.iter().find(|a| {
            matches!(
                a.kind,
                DiscordActivityKind::Playing | DiscordActivityKind::Competing
            )
        })
    }

    pub fn redact_for_public(&self) -> DiscordPresence {
        let mut d = self.clone();
        if let Some(v) = d.voice.as_mut() {
            v.channel = None;
            v.guild = None;
        }
        d
    }
}
