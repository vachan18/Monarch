//! Local calendar days without a time-zone database.
//!
//! The caller supplies the current UTC offset (from the operating system). Ranges spanning a
//! daylight-saving change are therefore off by up to one hour at their edges, which is
//! acceptable for activity statistics and keeps every computation deterministic.

pub const DAY_MS: i64 = 86_400_000;

/// "Now" as seen by the user: UTC time and the local UTC offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub now_ms: i64,
    pub utc_offset_ms: i64,
}

impl Clock {
    /// Days since 1970-01-01 in local time.
    #[must_use]
    pub fn today(self) -> i64 {
        (self.now_ms + self.utc_offset_ms).div_euclid(DAY_MS)
    }

    /// The UTC range `[from_ms, to_ms)` covering `days` local days ending with today.
    #[must_use]
    pub fn last_days(self, days: u32) -> DayRange {
        let days = days.max(1);
        let last = self.today();
        DayRange {
            first_day: last - i64::from(days) + 1,
            days,
            utc_offset_ms: self.utc_offset_ms,
        }
    }

    /// The single local day `days_ago` days before today.
    #[must_use]
    pub fn day(self, days_ago: u32) -> DayRange {
        DayRange {
            first_day: self.today() - i64::from(days_ago),
            days: 1,
            utc_offset_ms: self.utc_offset_ms,
        }
    }
}

/// Consecutive local days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayRange {
    /// Days since 1970-01-01 (local) of the first day.
    pub first_day: i64,
    pub days: u32,
    pub utc_offset_ms: i64,
}

impl DayRange {
    #[must_use]
    pub fn from_ms(self) -> i64 {
        self.first_day * DAY_MS - self.utc_offset_ms
    }

    #[must_use]
    pub fn to_ms(self) -> i64 {
        (self.first_day + i64::from(self.days)) * DAY_MS - self.utc_offset_ms
    }

    /// `YYYY-MM-DD` labels of every day, in order.
    #[must_use]
    pub fn labels(self) -> Vec<String> {
        (0..i64::from(self.days))
            .map(|n| day_label(self.first_day + n))
            .collect()
    }
}

/// `YYYY-MM-DD` of a day number (days since 1970-01-01), matching SQLite's `date()`.
#[must_use]
pub fn day_label(day: i64) -> String {
    // Howard Hinnant's civil-from-days algorithm.
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-02T10:00:00Z.
    const NOW: i64 = 1_796_205_600_000;

    #[test]
    fn labels_match_the_calendar() {
        assert_eq!(day_label(0), "1970-01-01");
        assert_eq!(day_label(-1), "1969-12-31");
        assert_eq!(day_label(20_513), "2026-03-01");
        assert_eq!(day_label(20_512), "2026-02-28");
        assert_eq!(day_label(19_782), "2024-02-29");
    }

    #[test]
    fn local_days_follow_the_offset() {
        let utc = Clock {
            now_ms: NOW,
            utc_offset_ms: 0,
        };
        assert_eq!(day_label(utc.today()), "2026-12-02");
        // 10:00 UTC is already 02:00 the next day... in UTC+16 (not real, but exercises math).
        let ahead = Clock {
            now_ms: NOW,
            utc_offset_ms: 16 * 3_600_000,
        };
        assert_eq!(day_label(ahead.today()), "2026-12-03");
        // India (UTC+05:30): local midnight is 18:30 UTC of the previous day.
        let india = Clock {
            now_ms: NOW,
            utc_offset_ms: 19_800_000,
        };
        let today = india.day(0);
        assert_eq!(today.labels(), ["2026-12-02"]);
        assert_eq!(today.from_ms(), NOW - 10 * 3_600_000 - 19_800_000);
        assert_eq!(today.to_ms() - today.from_ms(), DAY_MS);
    }

    #[test]
    fn ranges_cover_whole_days_ending_today() {
        let clock = Clock {
            now_ms: NOW,
            utc_offset_ms: 0,
        };
        let week = clock.last_days(7);
        assert_eq!(
            week.labels().first().map(String::as_str),
            Some("2026-11-26")
        );
        assert_eq!(week.labels().last().map(String::as_str), Some("2026-12-02"));
        assert!(week.to_ms() > NOW && week.from_ms() < NOW);
        assert_eq!(clock.last_days(0).days, 1);
        assert_eq!(clock.day(1).labels(), ["2026-12-01"]);
    }
}
