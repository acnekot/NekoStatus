//! Day bucketing and slice merging for `GET /api/v1/history`. Pure functions.

use nekostatus_protocol::{Audience, HistorySlice, KindTotal, UnixMillis};

use crate::db::{LogEntry, LogRow};

const DAY_MS: i64 = 86_400_000;

/// Days since 1970-01-01 for a proleptic Gregorian date (H. Hinnant).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Parse `YYYY-MM-DD` into days since epoch, validating the calendar date.
pub fn parse_date(s: &str) -> Option<i64> {
    let mut it = s.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    let d: u32 = it.next()?.parse().ok()?;
    if it.next().is_some()
        || !(1..=12).contains(&m)
        || !(1..=31).contains(&d)
        || !(1970..=9999).contains(&y)
    {
        return None;
    }
    let days = days_from_civil(y, m, d);
    (civil_from_days(days) == (y, m, d)).then_some(days)
}

pub fn format_date(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Local day number containing `ms`.
pub fn local_day(ms: UnixMillis, utc_offset_secs: i32) -> i64 {
    (ms + i64::from(utc_offset_secs) * 1000).div_euclid(DAY_MS)
}

/// `[start, end)` epoch-ms bounds of a local day.
pub fn day_bounds(days: i64, utc_offset_secs: i32) -> (UnixMillis, UnixMillis) {
    let start = days * DAY_MS - i64::from(utc_offset_secs) * 1000;
    (start, start + DAY_MS)
}

/// Turn transition rows into clipped, merged slices for one audience.
///
/// * Each row lasts until the next row (or `now`).
/// * Slices are clipped to `[day_start, min(day_end, now))`.
/// * Adjacent slices with the same `(kind, detail)` are merged.
pub fn build_slices(
    rows: &[LogRow],
    audience: Audience,
    day_start: UnixMillis,
    day_end: UnixMillis,
    now: UnixMillis,
) -> Vec<HistorySlice> {
    let limit = day_end.min(now);
    let mut out: Vec<HistorySlice> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let next = rows.get(i + 1).map_or(limit, |r| r.at);
        let start = row.at.max(day_start);
        let end = next.min(limit);
        if end <= start {
            continue;
        }
        let e: &LogEntry = match audience {
            Audience::Public => &row.public,
            Audience::Friend => &row.real,
        };
        match out.last_mut() {
            Some(last) if last.kind == e.kind && last.detail == e.detail && last.end == start => {
                last.end = end;
            }
            _ => out.push(HistorySlice {
                start,
                end,
                kind: e.kind,
                label: e.label.clone(),
                emoji: e.emoji.clone(),
                detail: e.detail.clone(),
            }),
        }
    }
    out
}

/// Total time per kind, longest first.
pub fn totals(slices: &[HistorySlice]) -> Vec<KindTotal> {
    let mut acc: Vec<KindTotal> = Vec::new();
    for s in slices {
        let ms = s.end - s.start;
        match acc.iter_mut().find(|t| t.kind == s.kind) {
            Some(t) => t.ms += ms,
            None => acc.push(KindTotal { kind: s.kind, ms }),
        }
    }
    acc.sort_by_key(|t| std::cmp::Reverse(t.ms));
    acc
}

#[cfg(test)]
mod tests {
    use super::*;
    use nekostatus_protocol::ActivityKind::{self, *};

    fn entry(kind: ActivityKind, detail: Option<&str>) -> LogEntry {
        LogEntry {
            kind,
            label: kind.default_label().into(),
            emoji: kind.default_emoji().into(),
            detail: detail.map(String::from),
        }
    }

    fn row(at: i64, public: ActivityKind, real: ActivityKind) -> LogRow {
        LogRow {
            at,
            public: entry(public, None),
            real: entry(real, None),
        }
    }

    #[test]
    fn civil_roundtrip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        for z in [-1000, 0, 11_017, 20_419, 30_000] {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
        assert_eq!(format_date(days_from_civil(2026, 11, 27)), "2026-11-27");
    }

    #[test]
    fn date_parsing_validates() {
        assert_eq!(
            parse_date("2026-11-27"),
            Some(days_from_civil(2026, 11, 27))
        );
        assert_eq!(parse_date("2024-02-29"), Some(days_from_civil(2024, 2, 29)));
        for bad in [
            "2026-02-30",
            "2025-02-29",
            "2026-13-01",
            "2026-1",
            "x",
            "2026-01-01-01",
            "",
        ] {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
    }

    #[test]
    fn day_bounds_respect_offset() {
        let day = days_from_civil(2026, 11, 27);
        let (s, e) = day_bounds(day, 8 * 3600);
        assert_eq!(e - s, DAY_MS);
        assert_eq!(local_day(s, 8 * 3600), day);
        assert_eq!(local_day(e - 1, 8 * 3600), day);
        assert_eq!(local_day(e, 8 * 3600), day + 1);
    }

    #[test]
    fn slices_clip_and_merge() {
        // Row before the day starts carries over; same public kind merges.
        let rows = vec![
            row(-50, Sleeping, Sleeping),
            row(100, Coding, Coding),
            row(200, Stealth, Gaming), // public sees Offline via stealth mask in practice
            row(300, Coding, Coding),
            row(400, Coding, DeepFlow),
        ];
        let pub_slices = build_slices(&rows, Audience::Public, 0, 1000, 600);
        let kinds: Vec<_> = pub_slices
            .iter()
            .map(|s| (s.kind, s.start, s.end))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (Sleeping, 0, 100),
                (Coding, 100, 200),
                (Stealth, 200, 300),
                (Coding, 300, 600)
            ]
        );
        let friend = build_slices(&rows, Audience::Friend, 0, 1000, 600);
        let kinds: Vec<_> = friend.iter().map(|s| s.kind).collect();
        assert_eq!(kinds, vec![Sleeping, Coding, Gaming, Coding, DeepFlow]);
        assert_eq!(friend.last().unwrap().end, 600, "clipped to now");
    }

    #[test]
    fn different_details_do_not_merge() {
        let mut a = row(0, Gaming, Gaming);
        a.public.detail = Some("A".into());
        let mut b = row(10, Gaming, Gaming);
        b.public.detail = Some("B".into());
        let s = build_slices(&[a, b], Audience::Public, 0, 100, 100);
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn empty_and_future() {
        assert!(build_slices(&[], Audience::Public, 0, 100, 50).is_empty());
        let rows = vec![row(0, Coding, Coding)];
        assert!(
            build_slices(&rows, Audience::Public, 1000, 2000, 500).is_empty(),
            "future day"
        );
    }

    #[test]
    fn totals_sum_and_sort() {
        let rows = vec![
            row(0, Coding, Coding),
            row(10, Idle, Idle),
            row(15, Coding, Coding),
            row(20, Idle, Idle),
        ];
        let s = build_slices(&rows, Audience::Public, 0, 100, 100);
        let t = totals(&s);
        assert_eq!(t[0], KindTotal { kind: Idle, ms: 85 });
        assert_eq!(
            t[1],
            KindTotal {
                kind: Coding,
                ms: 15
            }
        );
    }
}
