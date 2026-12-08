// `core::mem::take` fills its destination with `T::default()` in rustc and with
// zeros here, and those are one value only for a type whose default is zeros.
struct Counter {
    n: u64,
}

fn main() {
    let mut counter = Counter { n: 5 };
    let was = core::mem::take(&mut counter);
    println!("{}", was.n);
}
