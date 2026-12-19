// `core::mem::take` is `replace(dest, T::default())` in rustc, and this build's
// prelude now writes the same `Default`. A type that declares none is the missing
// bound rustc reports — `E0277`, "the trait bound `Counter: Default` is not
// satisfied" — at the call that needs it.
struct Counter {
    n: u64,
}

fn main() {
    let mut counter = Counter { n: 5 };
    let was = core::mem::take(&mut counter);
    println!("{}", was.n);
}
