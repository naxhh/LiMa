//! Login throttling: after a few failures for the same (username, address) further
//! attempts are refused for a while. In memory, so it resets when the server restarts.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Failed attempts allowed before the lockout starts.
const MAX_FAILURES: u32 = 5;
/// How long a key stays locked, and how long failures are remembered.
const LOCKOUT: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub struct LoginThrottle {
    entries: Mutex<HashMap<(String, String), Entry>>,
}

struct Entry {
    failures: u32,
    last_failure: Instant,
}

impl LoginThrottle {
    /// `Some(wait)` when this key is locked out.
    pub fn locked_for(&self, username: &str, ip: &str) -> Option<Duration> {
        let entries = self.entries.lock().unwrap();
        let entry = entries.get(&key(username, ip))?;
        let unlock = entry.last_failure + LOCKOUT;
        (entry.failures >= MAX_FAILURES)
            .then(|| unlock.saturating_duration_since(Instant::now()))
            .filter(|d| !d.is_zero())
    }

    pub fn record_failure(&self, username: &str, ip: &str) {
        let now = Instant::now();
        let mut entries = self.entries.lock().unwrap();
        entries.retain(|_, e| now.duration_since(e.last_failure) < LOCKOUT);
        let entry = entries.entry(key(username, ip)).or_insert(Entry {
            failures: 0,
            last_failure: now,
        });
        entry.failures += 1;
        entry.last_failure = now;
    }

    pub fn record_success(&self, username: &str, ip: &str) {
        self.entries.lock().unwrap().remove(&key(username, ip));
    }
}

fn key(username: &str, ip: &str) -> (String, String) {
    (username.trim().to_lowercase(), ip.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks_after_repeated_failures_per_username_and_address() {
        let t = LoginThrottle::default();
        for _ in 0..MAX_FAILURES - 1 {
            t.record_failure("Admin", "1.1.1.1");
        }
        assert!(t.locked_for("admin", "1.1.1.1").is_none());
        t.record_failure("ADMIN", "1.1.1.1");
        assert!(
            t.locked_for("admin", "1.1.1.1").is_some(),
            "case-insensitive"
        );
        assert!(t.locked_for("admin", "2.2.2.2").is_none(), "other address");
        assert!(t.locked_for("other", "1.1.1.1").is_none(), "other user");
        t.record_success("admin", "1.1.1.1");
        assert!(t.locked_for("admin", "1.1.1.1").is_none());
    }
}
