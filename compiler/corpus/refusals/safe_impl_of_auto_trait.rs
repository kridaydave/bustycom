// The promise an auto trait makes — that a value can cross a thread boundary —
// is one the compiler cannot check, so rustc makes only an `unsafe impl` write
// it. The safe spelling is rustc's E0200, and this build says the same.
struct Counter {
    hits: u64,
}

impl Send for Counter {}

fn main() {
    println!("{}", Counter { hits: 1 }.hits);
}
