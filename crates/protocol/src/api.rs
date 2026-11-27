//! Request / response bodies of the HTTP API that are not covered elsewhere.

use serde::{Deserialize, Serialize};

use crate::{ActivityKind, AppCategory, ManualOverride, OverrideMode, UnixMillis};

/// `POST /api/v1/heartbeat` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeartbeatAck {
    pub device_id: String,
    pub server_time: UnixMillis,
    /// Currently elected primary device.
    pub primary_device: Option<String>,
    /// Active manual override, so agents can e.g. clear Discord RPC on stealth.
    pub manual: Option<ManualOverride>,
}

/// `POST /api/v1/override` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverrideRequest {
    pub mode: OverrideMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    /// Auto-revert after this many seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<u64>,
}

/// `POST /api/v1/poke` body.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PokeRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

/// One merged time range on the 24 h status band.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistorySlice {
    pub start: UnixMillis,
    pub end: UnixMillis,
    pub kind: ActivityKind,
    pub label: String,
    pub emoji: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindTotal {
    pub kind: ActivityKind,
    pub ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppUsage {
    pub app: String,
    pub category: AppCategory,
    pub seconds: i64,
}

/// `GET /api/v1/history?date=YYYY-MM-DD`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryResponse {
    pub date: String,
    pub day_start: UnixMillis,
    pub day_end: UnixMillis,
    pub slices: Vec<HistorySlice>,
    pub totals: Vec<KindTotal>,
    pub top_apps: Vec<AppUsage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileLink {
    pub label: String,
    pub url: String,
}

/// `GET /api/v1/profile`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    #[serde(default)]
    pub bio: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub links: Vec<ProfileLink>,
    pub utc_offset_secs: i32,
    /// True when the request carried a valid friend key.
    pub friend: bool,
}
