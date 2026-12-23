//! Memory benchmarks: peak live heap and allocation count of one run of one case.
//!
//!   memory --list             print every case id
//!   memory --prepare <id>     generate the case's fixture
//!   memory --run <id>         run the case once and print `peak_bytes=N allocs=N`
//!
//! Both numbers are deterministic. They cover only the run itself: heap that already exists
//! when it starts (the loaded input, say) is not counted. `scripts/bench.sh` starts one process
//! per case and compares two builds.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// The system allocator, counting what is live now, the highest it got, and how many allocations.
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

fn grow(bytes: usize) {
    let live = LIVE.fetch_add(bytes, Relaxed) + bytes;
    PEAK.fetch_max(live, Relaxed);
    ALLOCS.fetch_add(1, Relaxed);
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            grow(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            grow(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            LIVE.fetch_sub(layout.size(), Relaxed);
            grow(new_size);
        }
        new
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cases = common::all();
    let find = |id: &str| {
        cases
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("no case {id:?}"))
    };
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--list"] => cases.iter().for_each(|c| println!("{}", c.id)),
        ["--prepare", id] => {
            find(id).prepare();
        }
        ["--run", id] => {
            let mut started = find(id).start();
            let live = LIVE.load(Relaxed);
            PEAK.store(live, Relaxed);
            let allocs = ALLOCS.load(Relaxed);
            let output = (started.run)();
            let peak = PEAK.load(Relaxed) - live;
            let allocs = ALLOCS.load(Relaxed) - allocs;
            drop(output);
            println!("peak_bytes={peak} allocs={allocs}");
        }
        _ => {
            eprintln!("usage: memory --list | --prepare <id> | --run <id>");
            std::process::exit(2);
        }
    }
}
