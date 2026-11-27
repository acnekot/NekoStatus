//! Shared wire types for NEKOSTATUS.
//!
//! Every component (server, agents, web, desktop) talks in these types.
//! Timestamps are always Unix epoch **milliseconds** ([`UnixMillis`]).
//!
//! Two audiences exist:
//! * [`Audience::Friend`] — opened with a valid `?key=`, sees everything the
//!   devices chose to report (already sanitized on-device by `privacy`).
//! * [`Audience::Public`] — anyone else; gets [`InferredView::redact_for_public`].

pub mod api;
pub mod device;
pub mod discord;
pub mod event;
pub mod manual;
pub mod text;
pub mod view;

mod redact;

pub use api::*;
pub use device::*;
pub use discord::*;
pub use event::*;
pub use manual::*;
pub use view::*;

/// Bumped on breaking wire changes.
pub const PROTOCOL_VERSION: u32 = 1;

/// Unix epoch milliseconds.
pub type UnixMillis = i64;
