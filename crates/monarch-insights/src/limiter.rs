//! Request limits for AI calls: a sliding one-minute window and a per-local-day budget.
//!
//! Limits count requests sent to a provider; cached answers are free. Counts are kept in
//! memory, so a restart resets them; provider-side limits still apply.

use std::collections::VecDeque;

use crate::time::{Clock, DAY_MS};

const MINUTE_MS: i64 = 60_000;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LimitError {
    #[error(
        "the limit of {limit} AI requests per minute was reached; try again in {retry_after_s} s"
    )]
    PerMinute { limit: u32, retry_after_s: i64 },
    #[error("the daily limit of {limit} AI requests was reached; it resets at local midnight")]
    PerDay { limit: u32 },
}

#[derive(Debug, Default)]
pub struct RateLimiter {
    recent: VecDeque<i64>,
    day: i64,
    used_today: u32,
}

impl RateLimiter {
    /// Records one request if both limits allow it.
    ///
    /// # Errors
    ///
    /// Returns which limit was reached; nothing is recorded then.
    pub fn acquire(
        &mut self,
        clock: Clock,
        per_minute: u32,
        per_day: u32,
    ) -> Result<(), LimitError> {
        self.roll(clock);
        if self.used_today >= per_day {
            return Err(LimitError::PerDay { limit: per_day });
        }
        if self.recent.len() >= per_minute as usize {
            let oldest = self.recent.front().copied().unwrap_or(clock.now_ms);
            let retry_after_s = ((oldest + MINUTE_MS - clock.now_ms) / 1_000).max(1);
            return Err(LimitError::PerMinute {
                limit: per_minute,
                retry_after_s,
            });
        }
        self.recent.push_back(clock.now_ms);
        self.used_today += 1;
        Ok(())
    }

    /// Requests sent today.
    pub fn used_today(&mut self, clock: Clock) -> u32 {
        self.roll(clock);
        self.used_today
    }

    fn roll(&mut self, clock: Clock) {
        while self
            .recent
            .front()
            .is_some_and(|&at| at <= clock.now_ms - MINUTE_MS)
        {
            self.recent.pop_front();
        }
        let today = clock.today();
        if today != self.day {
            self.day = today;
            self.used_today = 0;
        }
    }
}

const _: () = assert!(DAY_MS > MINUTE_MS);

#[cfg(test)]
mod tests {
    use super::*;

    fn at(now_ms: i64) -> Clock {
        Clock {
            now_ms,
            utc_offset_ms: 0,
        }
    }

    #[test]
    fn enforces_the_per_minute_window() {
        let mut limiter = RateLimiter::default();
        let start = 10 * DAY_MS;
        assert!(limiter.acquire(at(start), 2, 100).is_ok());
        assert!(limiter.acquire(at(start + 1_000), 2, 100).is_ok());
        assert_eq!(
            limiter.acquire(at(start + 2_000), 2, 100),
            Err(LimitError::PerMinute {
                limit: 2,
                retry_after_s: 58
            })
        );
        assert_eq!(
            limiter.used_today(at(start + 2_000)),
            2,
            "refusals are not counted"
        );
        assert!(limiter.acquire(at(start + 60_000), 2, 100).is_ok());
    }

    #[test]
    fn enforces_and_resets_the_daily_budget() {
        let mut limiter = RateLimiter::default();
        let start = 10 * DAY_MS + 1_000;
        assert!(limiter.acquire(at(start), 10, 1).is_ok());
        assert_eq!(
            limiter.acquire(at(start + MINUTE_MS), 10, 1),
            Err(LimitError::PerDay { limit: 1 })
        );
        assert!(
            limiter.acquire(at(11 * DAY_MS), 10, 1).is_ok(),
            "new local day"
        );
        assert_eq!(limiter.used_today(at(11 * DAY_MS)), 1);
    }
}
