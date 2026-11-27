//! Pure state arbitration & activity inference for NEKOSTATUS.
//!
//! Pipeline (all in [`Engine::evaluate`]):
//! 1. **Offline filter** — devices without a heartbeat for > 90 s are offline.
//! 2. **Arbitration** ([`arbitrate`]) — pick the primary device.
//! 3. **Rules** ([`rules`]) — Discord voice, calls, games, coding, browsing,
//!    video, phone scrolling, music, sleep, away…
//! 4. **Deep flow** — > 45 min continuous coding upgrades to `DeepFlow`.
//! 5. **Hysteresis** — a new activity must persist 10 s before it shows.
//! 6. **Manual override** — stealth / focus / custom text win over all.

pub mod arbitrate;
pub mod classify;
pub mod config;
pub mod engine;
pub mod rules;

pub use arbitrate::{Arbitration, arbitrate};
pub use classify::{classify, classify_ids, is_video_title};
pub use config::{InferenceConfig, TimeWindow, local_minute_of_day};
pub use engine::{Engine, EngineInput};
