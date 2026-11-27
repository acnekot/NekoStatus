//! The interface every platform collector implements.

use nekostatus_privacy::RawForeground;
use nekostatus_protocol::{AudioState, Battery, MediaInfo, Platform, ScreenState};
use tokio::sync::mpsc::UnboundedSender;

/// Push notifications from a collector's event sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Foreground app / title / media changed — report after the debounce.
    Changed,
    /// Screen on/off/lock changed — report immediately.
    Urgent,
}

pub type SignalSender = UnboundedSender<Signal>;

/// One raw, **unsanitized** sample. Never leaves the device as-is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawSnapshot {
    pub foreground: Option<RawForeground>,
    pub screen: ScreenState,
    pub idle_secs: u64,
    pub battery: Option<Battery>,
    pub media: Option<MediaInfo>,
    pub audio: Option<AudioState>,
    /// `None` = Wi-Fi state unknown / not applicable (don't report a zone).
    /// `Some(None)` = definitely not on Wi-Fi. `Some(Some(ssid))` = connected.
    pub wifi: Option<Option<String>>,
    pub load_avg: Option<f32>,
    /// Apps in use (taskbar windows / recent tasks), most relevant first.
    pub apps: Vec<RawApp>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawApp {
    pub app: RawForeground,
    pub focused: bool,
}

/// Implemented per platform. All methods may block; the runtime calls them
/// from blocking threads.
pub trait Collector: Send + 'static {
    fn platform(&self) -> Platform;

    /// Default device display name (host name, phone model…).
    fn device_name(&self) -> String;

    /// Start background event sources (window hooks, logcat…). They push
    /// [`Signal`]s; the runtime samples when it decides to report.
    fn start(&mut self, signals: SignalSender) -> anyhow::Result<()>;

    /// Take a full sample now.
    fn sample(&mut self) -> RawSnapshot;
}
