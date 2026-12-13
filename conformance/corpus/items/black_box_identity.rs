// kind = "pass"
// stdout = "scalar 42\nloop 14704655902313345071\ncore 42\ngeneric 5 true text\nref 7\nsome 42\nstring 3 abc\n"
// exit = 0
// notes = "`hint::black_box` returns its argument unchanged for a scalar, a reference, an `Option` and a `String`, and through a crate's own generic helper, through both `std::hint` and `core::hint`."
// ---
//
// `std::hint::black_box` is the identity the optimiser may not see through, and the
// value it hands back is the whole of its observable behaviour: a scalar it is looped
// over, a reference it must not chase, an `Option` it must keep, a `String` it returns
// whole. `bench/workload` is one of these — a `u64` inside a mixing loop — so the loop
// here is the same shape at a size a run can afford, and its pinned value is what rustc
// computes: an identity that changed the value, or dropped the argument, would move it.
//
// The `core::hint` path is pinned beside `std::hint`'s because a crate reaches the same
// item both ways and one of them being a re-export is a claim worth a case.
use std::hint::black_box;

mod core_path {
    use core::hint::black_box as core_box;

    pub fn twice(n: u64) -> u64 {
        core_box(n) * 2
    }
}

fn keep<T>(value: T) -> T {
    black_box(value)
}

fn mix(mut x: u64, n: u64) -> u64 {
    let mut i: u64 = 0;
    while i < n {
        x = x.wrapping_add(black_box(i).wrapping_mul(6364136223846793005u64));
        x ^= x >> 33;
        i = i + 1;
    }
    x
}

fn main() {
    println!("scalar {}", black_box(7u64) + black_box(35u64));
    println!("loop {}", mix(1, 10_000));
    println!("core {}", core_path::twice(black_box(21u64)));
    println!("generic {} {} {}", keep(5u64), keep(true), keep("text"));

    let n = 7u64;
    let r: &u64 = black_box(&n);
    println!("ref {}", *r);

    let o = black_box(Some(41u64));
    match o {
        Some(v) => println!("some {}", v + 1),
        None => println!("none"),
    }

    let s = black_box(String::from("abc"));
    println!("string {} {}", s.len(), s);
}
