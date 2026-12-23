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
        // Criterion calls the closure once per batch (warm-up, then every sample), and only for
        // cases the filter selects. The setup runs on the first call, so it is paid once, and only
        // for those cases.
        let mut started = None;
        criterion.bench_function(&case.id, |b| {
            let started = started.get_or_insert_with(|| case.start());
            b.iter_with_large_drop(|| (started.run)());
        });
    }
    criterion.final_summary();
}
