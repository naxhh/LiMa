//! Speed benchmarks (criterion). Run through `scripts/bench.sh`, which compares two builds.

mod common;

use std::time::Duration;

use criterion::Criterion;

fn main() {
    // Some cases take seconds per run, so few samples and a short window keep a full run short.
    let mut criterion = Criterion::default()
        .sample_size(10)
        .warm_up_time(Duration::from_millis(300))
        .measurement_time(Duration::from_secs(2))
        .configure_from_args();
    for case in common::all() {
        // The closure only runs for cases the filter selects, so setup is paid only for those.
        criterion.bench_function(&case.id, |b| {
            let mut started = case.start();
            b.iter_with_large_drop(|| (started.run)());
        });
    }
    criterion.final_summary();
}
