//! How much heap this compilation is holding, live, and where in the pipeline it
//! peaked.
//!
//! `Footprint` prices a structure from its own `Vec`s, which is the basis the
//! budget is written in, but a peak is not the sum of the structures a reader can
//! name: the trees between phases, the temporaries a phase leaves behind and the
//! slack the allocator keeps are all in it, and none of them is a field of
//! anything. This counts what the allocator handed out and has not been given
//! back, so the gap between that number and the sum of the named rows is what no
//! structure owns.
//!
//! Off by default. `enable` is called by a run that was asked to be measured, and
//! a disabled counter costs one relaxed load per allocation and nothing else; a
//! reading taken with the counter off is refused rather than printed as zero.
//!
//! What it does not see: the binary and its mappings, the stack, `mmap` a library
//! makes behind the allocator's back, and the linker, which is a child process.
//! Those are in `VmHWM` and not in `live`, and the two are printed side by side so
//! the difference is a reading rather than an inference.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};

/// The counter the driver installs as its global allocator.
pub struct Counting;

static ON: AtomicBool = AtomicBool::new(false);
/// Signed, because counting starts part-way through a process: a block allocated
/// before [`enable`] and freed after it is subtracted without ever having been
/// added, and the total is read as zero until the two sides balance. A test
/// binary — one process, many compiles — is where that happens on purpose.
static LIVE: AtomicIsize = AtomicIsize::new(0);
/// The high-water mark since the last [`reset_peak`]: one phase's own peak.
static PEAK: AtomicUsize = AtomicUsize::new(0);
/// The high-water mark since [`enable`]: never reset, so the number a run prints
/// at the end is the whole compile's, not the last phase's.
static PEAK_TOTAL: AtomicUsize = AtomicUsize::new(0);

fn grow(bytes: usize) {
    let live = LIVE.fetch_add(bytes as isize, Ordering::Relaxed).wrapping_add(bytes as isize);
    // A racing pair can leave `peak` a little low, never high: `fetch_max` is a
    // single read-modify-write, so the worst case is that one thread's larger
    // reading loses to another's. This compiler allocates on one thread; the
    // counter is atomic because the allocator is called from any of them.
    if live > 0 {
        let live = live as usize;
        PEAK.fetch_max(live, Ordering::Relaxed);
        PEAK_TOTAL.fetch_max(live, Ordering::Relaxed);
    }
}

fn shrink(bytes: usize) {
    LIVE.fetch_sub(bytes as isize, Ordering::Relaxed);
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() && ON.load(Ordering::Relaxed) {
            grow(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() && ON.load(Ordering::Relaxed) {
            grow(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if ON.load(Ordering::Relaxed) {
            shrink(layout.size());
        }
        unsafe { System.dealloc(ptr, layout) }
    }

    // The delta, not the old and new sizes: a realloc that grows by a page is one
    // page of new residency, and `System.realloc` may move the block without the
    // counter ever seeing a `dealloc`.
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let moved = unsafe { System.realloc(ptr, layout, new_size) };
        if !moved.is_null() && ON.load(Ordering::Relaxed) {
            match new_size.cmp(&layout.size()) {
                std::cmp::Ordering::Greater => grow(new_size - layout.size()),
                std::cmp::Ordering::Less => shrink(layout.size() - new_size),
                std::cmp::Ordering::Equal => {}
            }
        }
        moved
    }
}

/// Start counting. Idempotent; the counters begin at whatever is live now.
pub fn enable() {
    ON.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Bytes handed out and not yet returned, or zero while the two sides of the
/// counter have not balanced yet (see [`LIVE`]).
pub fn live() -> u64 {
    LIVE.load(Ordering::Relaxed).max(0) as u64
}

/// The high-water mark of [`live`] since the last [`reset_peak`].
pub fn peak() -> u64 {
    PEAK.load(Ordering::Relaxed) as u64
}

/// The high-water mark of [`live`] since [`enable`], across every reset.
pub fn peak_total() -> u64 {
    PEAK_TOTAL.load(Ordering::Relaxed) as u64
}

/// Begin a new high-water window at what is live now. A phase's own peak is then
/// the most it held on top of what it inherited.
pub fn reset_peak() {
    PEAK.store(live() as usize, Ordering::Relaxed);
}

/// Zero both counters. A test binary that runs many compiles in one process calls
/// this between them; a compiler process never needs it, because it is one run.
pub fn reset() {
    LIVE.store(0, Ordering::Relaxed);
    reset_peak();
}

/// The two structure rows a boundary reads beside the heap: what the parsed item
/// tree still holds, and what the resolver's tables hold.
///
/// They are set by the pipeline where those structures change, and read by
/// [`PhaseStamps::stamp`](crate::pipeline::PhaseStamps) at each boundary, so a row
/// and the heap it was read with describe the same instant. Both are capacity
/// bytes on the budget's basis, not live bytes, and the reading says which.
static AST: AtomicUsize = AtomicUsize::new(0);
static TOKENS: AtomicUsize = AtomicUsize::new(0);
static RESOLUTION: AtomicUsize = AtomicUsize::new(0);

/// Refresh all three rows at once, where the item list and the resolver are in
/// scope together.
pub fn set_rows(ast: u64, tokens: u64, resolution: u64) {
    AST.store(ast as usize, Ordering::Relaxed);
    TOKENS.store(tokens as usize, Ordering::Relaxed);
    RESOLUTION.store(resolution as usize, Ordering::Relaxed);
}

/// Refresh the two rows the parsed item list owns, leaving the resolver's alone.
pub fn set_tree_rows(ast: u64, tokens: u64) {
    AST.store(ast as usize, Ordering::Relaxed);
    TOKENS.store(tokens as usize, Ordering::Relaxed);
}

/// `(ast, tokens, resolution)`, in capacity bytes.
pub fn rows() -> (u64, u64, u64) {
    (AST.load(Ordering::Relaxed) as u64,
     TOKENS.load(Ordering::Relaxed) as u64,
     RESOLUTION.load(Ordering::Relaxed) as u64)
}

/// One phase boundary's heap reading.
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    /// The phase whose boundary this is, as `Phase::name` spells it.
    pub phase: &'static str,
    /// Live heap bytes at the boundary.
    pub live: u64,
    /// The high-water mark of live bytes since the previous boundary.
    pub peak: u64,
    /// Capacity bytes the parsed item tree still held — its statement trees and
    /// its token streams — and the resolver's tables.
    pub ast: u64,
    pub tokens: u64,
    pub resolution: u64,
}

/// Record one boundary and start a new peak window at it.
pub fn boundary(phase: &'static str) -> Reading {
    let live = live();
    let peak = peak();
    let (ast, tokens, resolution) = rows();
    reset_peak();
    Reading { phase, live, peak, ast, tokens, resolution }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counter follows an allocation through its life. The assertions are
    /// written so that another test allocating on another thread — every test in
    /// this crate shares one process — can only make them truer: only growth is
    /// asserted, and the block is large enough that a concurrent allocation would
    /// have to be larger still to hide it.
    #[test]
    fn the_counter_counts_live_bytes_and_keeps_the_peak() {
        const BLOCK: usize = 8 << 20;
        enable();
        let before = live();
        let block = vec![0u8; BLOCK];
        let held = live();
        assert!(held >= before + BLOCK as u64, "a live block is counted: {held} against {before}");
        assert!(peak() >= held, "the peak keeps it while it is live");
        assert!(peak_total() >= held, "the whole-run peak keeps it too");
        drop(block);
        assert!(live() < held, "the drop gives the bytes back: {} against {held}", live());
    }
}
