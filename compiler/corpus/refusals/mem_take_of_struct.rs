// `core::mem::take` fills its destination with `T::default()` in rustc and with
// zeros here, and those are one value only for a type whose default is zeros.
struct Counter {
    n: u64,
}

// `Default` is what `core::mem::take` fills its destination with, and a type
// without one is rustc's E0277 rather than a claim about this build: this build
// fills zeros, so the gap is real for any `Default` whose value is not zeros.
impl Default for Counter {
    fn default() -> Counter {
        Counter { n: 7 }
    }
}

fn main() {
    let mut counter = Counter { n: 5 };
    let was = core::mem::take(&mut counter);
    println!("{}", was.n);
}
