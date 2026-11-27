//! Shared runtime for every NEKOSTATUS agent (Windows, Android, later
//! macOS/Linux). Platform crates only implement [`Collector`].

pub mod client;
pub mod collector;
pub mod config;
pub mod control;
pub mod discord;
pub mod runner;

pub use collector::{Collector, RawApp, RawSnapshot, Signal, SignalSender};
pub use config::{AgentConfig, paths};
pub use nekostatus_privacy::RawForeground;
pub use runner::{preview, run};
