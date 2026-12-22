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
/// Most keys remembered at once, so a flood of distinct usernames cannot grow memory without
/// limit. Callers keep each username short (see `MAX_USERNAME_CHARS` in the login route).
const MAX_ENTRIES: usize = 10_000;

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
        let key = key(username, ip);
        if entries.len() >= MAX_ENTRIES && !entries.contains_key(&key) {
            // Still full after dropping the expired keys: make room by dropping the oldest key
            // that is not locked yet, and a locked one only when every key is locked.
            let evict = entries
                .iter()
                .min_by_key(|(_, e)| (e.failures >= MAX_FAILURES, e.last_failure))
                .map(|(k, _)| k.clone());
            if let Some(k) = evict {
                entries.remove(&k);
            }
        }
        let entry = entries.entry(key).or_insert(Entry {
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

    #[test]
    fn surrounding_spaces_and_case_share_one_key() {
        let t = LoginThrottle::default();
        for name in [" Admin", "ADMIN ", "  admin  ", "aDmIn", "admin"] {
            t.record_failure(name, "1.1.1.1");
        }
        assert!(t.locked_for(" admin ", "1.1.1.1").is_some());
        assert_eq!(t.entries.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_map_never_grows_past_the_cap() {
        let t = LoginThrottle::default();
        for i in 0..MAX_ENTRIES + 500 {
            t.record_failure(&format!("user{i}"), "1.1.1.1");
        }
        assert_eq!(t.entries.lock().unwrap().len(), MAX_ENTRIES);
    }

    #[test]
    fn a_flood_of_new_keys_evicts_unlocked_keys_before_a_lockout() {
        let t = LoginThrottle::default();
        for _ in 0..MAX_FAILURES {
            t.record_failure("victim", "1.1.1.1");
        }
        assert!(t.locked_for("victim", "1.1.1.1").is_some());
        for i in 0..MAX_ENTRIES + 1000 {
            t.record_failure(&format!("junk{i}"), "9.9.9.9");
        }
        assert!(
            t.locked_for("victim", "1.1.1.1").is_some(),
            "the lockout survived the flood"
        );
        assert_eq!(t.entries.lock().unwrap().len(), MAX_ENTRIES);
    }

    #[test]
    fn a_known_key_keeps_counting_when_the_map_is_full() {
        let t = LoginThrottle::default();
        for i in 0..MAX_ENTRIES {
            t.record_failure(&format!("user{i}"), "1.1.1.1");
        }
        for _ in 0..MAX_FAILURES {
            t.record_failure("user0", "1.1.1.1");
        }
        assert!(t.locked_for("user0", "1.1.1.1").is_some());
        assert_eq!(t.entries.lock().unwrap().len(), MAX_ENTRIES);
    }
}
