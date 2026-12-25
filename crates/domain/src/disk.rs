//! Keeping some disk space free: large writes are refused before they fill a disk.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Space kept free on each disk, unless `LIMA_MIN_FREE_BYTES` says otherwise.
pub const DEFAULT_MIN_FREE: u64 = 1024 * 1024 * 1024;

/// A long write looks at the free space again after this many bytes.
const CHECK_EVERY: u64 = 16 * 1024 * 1024;

/// Bytes free on the disk that holds a path; `None` when it can't be told.
type FreeSpace = dyn Fn(&Path) -> Option<u64> + Send + Sync;

/// Refuses writes that would leave less than a minimum free on the disk they go to.
#[derive(Clone)]
pub struct DiskGuard {
    min_free: u64,
    free_space: Arc<FreeSpace>,
}

/// A write that doesn't fit. As an `io::Error` its kind is `StorageFull`, like the error of a
/// disk that really is full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskFull {
    pub needed: u64,
    /// What can still be written while keeping the minimum free.
    pub available: u64,
}

impl std::fmt::Display for DiskFull {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "not enough disk space ({} bytes needed, {} available)",
            self.needed, self.available
        )
    }
}

impl std::error::Error for DiskFull {}

impl From<DiskFull> for io::Error {
    fn from(e: DiskFull) -> Self {
        io::Error::new(io::ErrorKind::StorageFull, e)
    }
}

impl std::fmt::Debug for DiskGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiskGuard")
            .field("min_free", &self.min_free)
            .finish_non_exhaustive()
    }
}

impl DiskGuard {
    /// Keeps `min_free` bytes free; 0 turns the check off.
    pub fn new(min_free: u64) -> Self {
        Self::with_free_space(min_free, |path| {
            // Some network and FUSE mounts report no size at all: that is unknown, not full.
            fs4::statvfs(path)
                .ok()
                .filter(|disk| disk.total_space() > 0)
                .map(|disk| disk.available_space())
        })
    }

    /// Takes the free space from `free_space` instead of the disk (for tests).
    pub fn with_free_space(
        min_free: u64,
        free_space: impl Fn(&Path) -> Option<u64> + Send + Sync + 'static,
    ) -> Self {
        Self {
            min_free,
            free_space: Arc::new(free_space),
        }
    }

    /// Reads `LIMA_MIN_FREE_BYTES`.
    pub fn from_env() -> Self {
        Self::new(parse_min_free(
            std::env::var("LIMA_MIN_FREE_BYTES").ok().as_deref(),
        ))
    }

    pub fn min_free(&self) -> u64 {
        self.min_free
    }

    /// Whether `bytes` more fit on the disk that holds `path` (which must exist). When the free
    /// space can't be told, they do.
    pub fn check(&self, path: &Path, bytes: u64) -> Result<(), DiskFull> {
        if self.min_free == 0 {
            return Ok(());
        }
        let Some(free) = (self.free_space)(path) else {
            return Ok(());
        };
        let available = free.saturating_sub(self.min_free);
        if bytes > available {
            return Err(DiskFull {
                needed: bytes,
                available,
            });
        }
        Ok(())
    }

    /// Whether files of these sizes, one by one, can be copied into `to` and deleted from `from`.
    /// On one disk (two mounts of it, as Docker makes them) that needs room for the largest file,
    /// and only for a moment, so the minimum doesn't count.
    pub fn check_move(&self, from: &Path, to: &Path, sizes: &[u64]) -> Result<(), DiskFull> {
        if !same_disk(from, to) {
            return self.check(to, sizes.iter().sum());
        }
        let needed = sizes.iter().copied().max().unwrap_or(0);
        match (self.free_space)(to) {
            Some(available) if self.min_free > 0 && needed > available => {
                Err(DiskFull { needed, available })
            }
            _ => Ok(()),
        }
    }

    /// For a write to the disk that holds `path` whose size isn't known or can't be trusted, or
    /// that others may be competing with.
    pub fn meter(&self, path: &Path) -> DiskMeter {
        DiskMeter {
            guard: self.clone(),
            path: path.to_path_buf(),
            until_check: 0,
        }
    }
}

#[cfg(unix)]
fn same_disk(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_disk(_: &Path, _: &Path) -> bool {
    false
}

/// Follows one long write, checking the free space as it grows.
pub struct DiskMeter {
    guard: DiskGuard,
    path: PathBuf,
    until_check: u64,
}

impl DiskMeter {
    /// Call before writing each `bytes`. Looks at the disk the first time, then every 16 MiB.
    pub fn before_write(&mut self, bytes: u64) -> Result<(), DiskFull> {
        if bytes > self.until_check {
            self.guard.check(&self.path, bytes)?;
            self.until_check = CHECK_EVERY.max(bytes);
        }
        self.until_check -= bytes;
        Ok(())
    }
}

/// Empty or garbage means the default; 0 turns the check off.
fn parse_min_free(value: Option<&str>) -> u64 {
    value
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(DEFAULT_MIN_FREE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    const MIB: u64 = 1024 * 1024;

    #[test]
    fn keeps_the_minimum_free() {
        let guard = DiskGuard::with_free_space(100, |_| Some(150));
        assert_eq!(guard.check(Path::new("/"), 50), Ok(()));
        let full = DiskFull {
            needed: 51,
            available: 50,
        };
        assert_eq!(guard.check(Path::new("/"), 51), Err(full));
        assert_eq!(io::Error::from(full).kind(), io::ErrorKind::StorageFull);

        let below = DiskGuard::with_free_space(100, |_| Some(10));
        assert_eq!(below.check(Path::new("/"), 1).unwrap_err().available, 0);
    }

    #[test]
    fn off_or_unknown_allows_everything() {
        let off = DiskGuard::with_free_space(0, |_| Some(0));
        assert_eq!(off.check(Path::new("/"), u64::MAX), Ok(()));
        let unknown = DiskGuard::with_free_space(100, |_| None);
        assert_eq!(unknown.check(Path::new("/"), u64::MAX), Ok(()));
    }

    #[test]
    fn reads_the_real_disk() {
        let dir = std::env::temp_dir();
        assert_eq!(DiskGuard::new(1).check(&dir, 0), Ok(()));
        assert!(DiskGuard::new(u64::MAX).check(&dir, 1).is_err());
    }

    #[test]
    fn a_long_write_stops_when_the_space_goes() {
        let free = Arc::new(AtomicU64::new(100 * MIB));
        let disk = free.clone();
        let guard =
            DiskGuard::with_free_space(50 * MIB, move |_| Some(disk.load(Ordering::Relaxed)));
        let mut meter = guard.meter(Path::new("/"));
        meter.before_write(MIB).unwrap();
        // Something else fills the disk: noticed within the next 16 MiB.
        free.store(10 * MIB, Ordering::Relaxed);
        let written = (0..64)
            .take_while(|_| meter.before_write(MIB).is_ok())
            .count();
        assert_eq!(written, 15);
    }

    #[test]
    #[cfg(unix)]
    fn a_move_needs_room_for_every_file_only_on_another_disk() {
        let (here, there) = (std::env::temp_dir(), Path::new("/proc"));
        let full = |needed, available| Err(DiskFull { needed, available });
        // 60 free, 50 of them to be kept.
        let guard = DiskGuard::with_free_space(50, |_| Some(60));
        assert_eq!(guard.check_move(&here, &here, &[30, 60, 40]), Ok(()));
        assert_eq!(guard.check_move(&here, &here, &[30, 61]), full(61, 60));
        assert_eq!(guard.check_move(&here, there, &[4, 6]), Ok(()));
        assert_eq!(guard.check_move(&here, there, &[5, 6]), full(11, 10));
        let off = DiskGuard::with_free_space(0, |_| Some(0));
        assert_eq!(off.check_move(&here, &here, &[1]), Ok(()));
        assert_eq!(off.check_move(&here, there, &[1]), Ok(()));
    }

    #[test]
    fn the_setting_has_a_default_and_an_off() {
        assert_eq!(parse_min_free(None), DEFAULT_MIN_FREE);
        assert_eq!(parse_min_free(Some("")), DEFAULT_MIN_FREE);
        assert_eq!(parse_min_free(Some("lots")), DEFAULT_MIN_FREE);
        assert_eq!(parse_min_free(Some(" 5000 ")), 5000);
        assert_eq!(parse_min_free(Some("0")), 0);
    }
}
