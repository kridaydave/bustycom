// Module-level `static`s with real storage: a folded initialiser that is a call
// to a constructor, one address for the whole program, a mutable static written
// under `unsafe`, and a static an atomic counts in.

use std::sync::atomic::{AtomicUsize, Ordering};

// proc-macro2's shape: a `static` of a type with interior mutability, built by a
// `const fn` that calls two other constructors, then mutated through `&self`.
struct Latch {
    state: AtomicUsize,
    runs: AtomicUsize,
}

impl Latch {
    pub const fn new() -> Latch {
        Latch { state: AtomicUsize::new(0), runs: AtomicUsize::new(0) }
    }

    fn run_once(&self) {
        if self.state.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            self.runs.fetch_add(1, Ordering::SeqCst);
        }
    }
}

static LATCH: Latch = Latch::new();

// A `static` whose initialiser holds an `Option`: `None` for the absent field and
// `Some(..)` for the set one. The prologue that makes a container local start
// empty must not run over a static's storage.
struct Limits {
    ceiling: Option<u32>,
    floor: Option<u32>,
}

static LIMITS: Limits = Limits { ceiling: None, floor: Some(4) };

struct Pair {
    left: i64,
    right: i64,
}

impl Pair {
    pub const fn new(left: i64, right: i64) -> Pair {
        Pair { left, right }
    }
}

static PAIR: Pair = Pair::new(3, 4);
static mut COUNTER: i64 = 0;
static COUNTED: AtomicUsize = AtomicUsize::new(0);

static NUMBER: i64 = 5;

fn number_address() -> usize {
    &NUMBER as *const i64 as usize
}

fn number_address_again() -> usize {
    &NUMBER as *const i64 as usize
}

fn bump() -> i64 {
    unsafe {
        COUNTER += 1;
        COUNTER
    }
}

// A body that only writes the static, so the name is materialised for a write
// that never reads it.
fn reset() {
    unsafe {
        COUNTER = 0;
    }
}

fn raise() {
    COUNTED.store(COUNTED.load(Ordering::SeqCst) + 1, Ordering::SeqCst);
}

fn main() {
    println!("{} {}", PAIR.left, PAIR.right);
    println!("{}", (number_address() == number_address_again()) as i32);
    println!("{} {}", bump(), bump());
    reset();
    println!("{}", bump());
    raise();
    raise();
    raise();
    println!("{}", COUNTED.load(Ordering::SeqCst));
    LATCH.run_once();
    LATCH.run_once();
    println!("{} {}", LATCH.state.load(Ordering::SeqCst), LATCH.runs.load(Ordering::SeqCst));
    println!("{}", LIMITS.ceiling.is_some() as i32);
    match LIMITS.floor {
        Option::Some(value) => println!("{}", value),
        Option::None => println!("none"),
    }
}
