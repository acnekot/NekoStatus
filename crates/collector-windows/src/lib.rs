//! Windows collector.
//!
//! * Foreground window → exe (+ FileDescription as display name) + title.
//! * Idle from `GetLastInputInfo`; lock from `OpenInputDesktop`/LockApp.
//! * Battery from `GetSystemPowerStatus` (desktops report none).
//! * Media from the system-wide SMTC session (Spotify, browsers, 网易云…).
//! * Wi-Fi SSID from `netsh wlan show interfaces` → mapped to a zone on-device.
//!
//! A light watcher thread checks the foreground window/lock state once per
//! second (a couple of cheap user32 calls) and the SMTC track every 5 s.

#[cfg(windows)]
mod imp;

pub mod util;

#[cfg(windows)]
pub use imp::WindowsCollector;
