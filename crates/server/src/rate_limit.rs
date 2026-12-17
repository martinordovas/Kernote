//! In-memory rate limiting for public authentication endpoints.
//!
//! Kernote runs as a single process with one SQLite writer, so a bounded
//! in-memory sliding-window limiter is sufficient and avoids a migration.
//! Limits are keyed by client IP and, where applicable, normalized email or
//! user id.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};

/// Per-endpoint limits within one sliding window.
#[derive(Debug, Clone, Copy)]
pub struct AuthRateLimit {
    pub window: Duration,
    pub login_account: usize,
    pub login_ip: usize,
    pub register_ip: usize,
    pub verify_ip: usize,
    pub resend_account: usize,
    pub resend_ip: usize,
}

impl Default for AuthRateLimit {
    fn default() -> Self {
        Self {
            window: Duration::from_secs(15 * 60),
            login_account: 10,
            login_ip: 30,
            register_ip: 10,
            verify_ip: 30,
            resend_account: 3,
            resend_ip: 10,
        }
    }
}

#[derive(Clone)]
pub struct RateLimiter {
    config: AuthRateLimit,
    entries: Arc<Mutex<HashMap<String, VecDeque<i64>>>>,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new(AuthRateLimit::default())
    }
}

impl std::fmt::Debug for RateLimiter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RateLimiter")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl RateLimiter {
    pub fn new(config: AuthRateLimit) -> Self {
        Self {
            config,
            entries: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn config(&self) -> AuthRateLimit {
        self.config
    }

    /// Atomically check all limits and record one attempt for each key if all
    /// limits allow it. Returns the maximum retry-after in seconds when denied.
    pub fn check_and_record(
        &self,
        checks: &[(&str, usize)],
        now: DateTime<Utc>,
    ) -> Result<(), u64> {
        let now_ms = now.timestamp_millis();
        let window_ms = self.config.window.as_millis().min(i64::MAX as u128) as i64;
        let mut entries = self.lock_entries();

        let mut retry_after_secs: Option<u64> = None;
        for (key, max) in checks {
            let queue = entries.entry((*key).to_owned()).or_default();
            prune_queue(queue, now_ms, window_ms);
            if *max == 0 || queue.len() >= *max {
                let wait_ms = queue
                    .front()
                    .map(|oldest| (oldest + window_ms - now_ms).max(1))
                    .unwrap_or(1);
                let seconds = ((wait_ms as u64).saturating_add(999)) / 1000;
                let seconds = seconds.max(1);
                retry_after_secs = Some(retry_after_secs.map_or(seconds, |prev| prev.max(seconds)));
            }
        }
        if let Some(seconds) = retry_after_secs {
            return Err(seconds);
        }

        for (key, _) in checks {
            if let Some(queue) = entries.get_mut(*key) {
                queue.push_back(now_ms);
            }
        }
        if entries.len() > 2048 {
            entries.retain(|_, queue| {
                prune_queue(queue, now_ms, window_ms);
                !queue.is_empty()
            });
        }
        Ok(())
    }

    pub fn check_login(&self, client_ip: &str, email: &str, now: DateTime<Utc>) -> Result<(), u64> {
        let account_key = format!("login:account:{}", email.to_lowercase());
        let ip_key = format!("login:ip:{client_ip}");
        self.check_and_record(
            &[
                (&account_key, self.config.login_account),
                (&ip_key, self.config.login_ip),
            ],
            now,
        )
    }

    pub fn check_register(&self, client_ip: &str, now: DateTime<Utc>) -> Result<(), u64> {
        let key = format!("register:ip:{client_ip}");
        self.check_and_record(&[(&key, self.config.register_ip)], now)
    }

    pub fn check_verify_email(&self, client_ip: &str, now: DateTime<Utc>) -> Result<(), u64> {
        let key = format!("verify-email:ip:{client_ip}");
        self.check_and_record(&[(&key, self.config.verify_ip)], now)
    }

    pub fn check_resend_verification(
        &self,
        client_ip: &str,
        user_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), u64> {
        let account_key = format!("resend:account:{user_id}");
        let ip_key = format!("resend:ip:{client_ip}");
        self.check_and_record(
            &[
                (&account_key, self.config.resend_account),
                (&ip_key, self.config.resend_ip),
            ],
            now,
        )
    }

    fn lock_entries(&self) -> MutexGuard<'_, HashMap<String, VecDeque<i64>>> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn prune_queue(queue: &mut VecDeque<i64>, now_ms: i64, window_ms: i64) {
    let cutoff = now_ms.saturating_sub(window_ms);
    while queue.front().is_some_and(|timestamp| *timestamp <= cutoff) {
        queue.pop_front();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn ts(seconds: i64) -> DateTime<Utc> {
        Utc.timestamp_opt(seconds, 0).single().unwrap()
    }

    #[test]
    fn limits_attempts_and_reports_retry_after() {
        let config = AuthRateLimit {
            window: Duration::from_secs(60),
            login_account: 2,
            login_ip: 10,
            ..AuthRateLimit::default()
        };
        let limiter = RateLimiter::new(config);

        assert_eq!(
            limiter.check_login("127.0.0.1", "a@example.com", ts(100)),
            Ok(())
        );
        assert_eq!(
            limiter.check_login("127.0.0.1", "A@example.com", ts(110)),
            Ok(())
        );
        let retry = limiter
            .check_login("127.0.0.1", "a@example.com", ts(120))
            .unwrap_err();
        assert_eq!(retry, 40, "oldest attempt at 100 expires at 160");
        // Denied attempts do not extend the window; other accounts/IPs are
        // unaffected, and the slot frees up when the oldest attempt expires.
        assert_eq!(
            limiter.check_login("127.0.0.2", "b@example.com", ts(121)),
            Ok(())
        );
        assert_eq!(
            limiter.check_login("127.0.0.1", "a@example.com", ts(160)),
            Ok(())
        );
    }

    #[test]
    fn window_expiry_resets_attempts() {
        let config = AuthRateLimit {
            window: Duration::from_secs(60),
            register_ip: 1,
            ..AuthRateLimit::default()
        };
        let limiter = RateLimiter::new(config);

        assert_eq!(limiter.check_register("ip", ts(0)), Ok(()));
        assert!(limiter.check_register("ip", ts(30)).is_err());
        assert_eq!(limiter.check_register("ip", ts(60)), Ok(()));
    }

    #[test]
    fn multiple_limits_are_atomic() {
        let config = AuthRateLimit {
            window: Duration::from_secs(60),
            resend_account: 5,
            resend_ip: 1,
            ..AuthRateLimit::default()
        };
        let limiter = RateLimiter::new(config);

        assert_eq!(
            limiter.check_resend_verification("ip", "user-a", ts(0)),
            Ok(())
        );
        // IP limit denies both the same user and another account; no account
        // attempt is recorded for the denied call.
        assert!(limiter
            .check_resend_verification("ip", "user-b", ts(10))
            .is_err());
        assert_eq!(
            limiter.check_resend_verification("other-ip", "user-b", ts(10)),
            Ok(())
        );
    }
}
