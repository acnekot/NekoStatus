//! Server-Sent Events payloads for `GET /api/v1/stream`.

use serde::{Deserialize, Serialize};

use crate::{InferredView, UnixMillis};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Poke {
    pub at: UnixMillis,
    /// Optional visitor nickname (sanitized server-side).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

/// One SSE message. Serialized as `{"type": "...", "data": ...}`; the SSE
/// `event:` field is [`SseEvent::name`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum SseEvent {
    State(Box<InferredView>),
    Viewers { count: u32 },
    Poke(Poke),
    Ping { at: UnixMillis },
}

impl SseEvent {
    pub fn name(&self) -> &'static str {
        match self {
            SseEvent::State(_) => "state",
            SseEvent::Viewers { .. } => "viewers",
            SseEvent::Poke(_) => "poke",
            SseEvent::Ping { .. } => "ping",
        }
    }
}
