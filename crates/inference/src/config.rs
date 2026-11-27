use serde::{Deserialize, Serialize};

/// Half-open local-time window `[start, end)` in minutes after midnight.
/// Wraps across midnight when `start > end` (e.g. 23:00–07:00).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeWindow {
    pub start_min: u32,
    pub end_min: u32,
}

impl TimeWindow {
    pub const fn hm(start_h: u32, start_m: u32, end_h: u32, end_m: u32) -> Self {
        Self {
            start_min: start_h * 60 + start_m,
            end_min: end_h * 60 + end_m,
        }
    }

    pub fn contains(&self, minute_of_day: u32) -> bool {
        let m = minute_of_day % 1440;
        if self.start_min <= self.end_min {
            m >= self.start_min && m < self.end_min
        } else {
            m >= self.start_min || m < self.end_min
        }
    }
}

/// Minutes after local midnight for `now_ms` at a fixed UTC offset.
pub fn local_minute_of_day(now_ms: i64, utc_offset_secs: i32) -> u32 {
    let secs = now_ms.div_euclid(1000) + i64::from(utc_offset_secs);
    (secs.rem_euclid(86_400) / 60) as u32
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InferenceConfig {
    /// No heartbeat for longer than this ⇒ device offline. (90 s)
    pub offline_after_ms: i64,
    /// Desktop input idle above this ⇒ desktop not "active". (45 s)
    pub desktop_idle_secs: u64,
    /// A new activity must persist this long before it is shown. (10 s)
    pub hysteresis_ms: i64,
    /// Continuous coding longer than this ⇒ "深度心流". (45 min)
    pub deep_flow_ms: i64,
    /// Non-coding gaps shorter than this keep the coding streak alive. (5 min)
    pub coding_grace_ms: i64,
    /// Fixed local UTC offset (the server may update it for DST).
    pub utc_offset_secs: i32,
    /// Phone use in this window is "熬夜刷手机". (00:00–05:00)
    pub late_night: TimeWindow,
    /// Nothing active in this window ⇒ "睡着了". (23:30–07:30)
    pub sleep_window: TimeWindow,
    /// Wider window where a charging, screen-off phone also implies sleep.
    /// (21:30–11:00)
    pub charging_sleep_window: TimeWindow,
}

impl Default for InferenceConfig {
    fn default() -> Self {
        Self {
            offline_after_ms: 90_000,
            desktop_idle_secs: 45,
            hysteresis_ms: 10_000,
            deep_flow_ms: 45 * 60_000,
            coding_grace_ms: 5 * 60_000,
            utc_offset_secs: 0,
            late_night: TimeWindow::hm(0, 0, 5, 0),
            sleep_window: TimeWindow::hm(23, 30, 7, 30),
            charging_sleep_window: TimeWindow::hm(21, 30, 11, 0),
        }
    }
}

impl InferenceConfig {
    pub fn local_minute(&self, now_ms: i64) -> u32 {
        local_minute_of_day(now_ms, self.utc_offset_secs)
    }
}
