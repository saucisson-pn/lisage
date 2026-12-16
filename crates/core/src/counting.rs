//! The counting allocator (M2-17, issue #29, ADR-0113): the PERF-1
//! lesson made a gate. The allocation traffic of a deterministic
//! construction is itself deterministic, so a counting global
//! allocator turns the allocation-regression question into a pinned
//! threshold - the budgets live in the gate that measures them and
//! CI enforces them at every run.
//!
//! The allocator is a library type on purpose: the library never
//! installs it globally (the global allocator belongs to the binary,
//! ADR-0113 decision 4); the gate binaries of the core gates install
//! it through `#[global_allocator]` and measure their own traffic.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

/// Number of allocations that crossed the allocator.
static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

/// Sum of the requested sizes of those allocations, in bytes.
static BYTES: AtomicU64 = AtomicU64::new(0);

/// A global allocator wrapper counting the allocations that cross
/// it: delegation to `System`, a relaxed bump before it. The
/// counting is relaxed on purpose - the gates read whole windows
/// around their measured work, no thread races a threshold.
pub struct CountingAllocator;

impl CountingAllocator {
    /// Allocations counted since the last [`Self::reset`].
    pub fn allocations() -> u64 {
        ALLOCATIONS.load(Ordering::Relaxed)
    }

    /// Bytes requested by those allocations.
    pub fn bytes_allocated() -> u64 {
        BYTES.load(Ordering::Relaxed)
    }

    /// Zero the counters. Call immediately before the measured
    /// window.
    pub fn reset() {
        ALLOCATIONS.store(0, Ordering::Relaxed);
        BYTES.store(0, Ordering::Relaxed);
    }

    /// Count one allocation of `size` bytes.
    fn count(size: u64) {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(size, Ordering::Relaxed);
    }
}

// SAFETY: every method forwards to System unchanged; the counting
// is a relaxed atomic bump before the delegation.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::count(layout.size() as u64);
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Self::count(layout.size() as u64);
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        Self::count(new_size as u64);
        unsafe { System.realloc(pointer, layout, new_size) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
}
