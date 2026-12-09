// `unsafe` on an impl promises that a trait's invariants — the ones the compiler
// cannot check — are upheld. `Clone` makes no such promise, so writing `unsafe
// impl Clone` claims a contract the trait never made: rustc's E0199, and this
// build says the same.
struct Wrap {
    id: u64,
}

unsafe impl Clone for Wrap {
    fn clone(&self) -> Wrap {
        Wrap { id: self.id }
    }
}

fn main() {
    println!("{}", Wrap { id: 3 }.id);
}
