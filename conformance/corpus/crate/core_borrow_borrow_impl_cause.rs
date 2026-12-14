// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// Promoted 2026-12-14 with its sibling (`core/borrow_borrow_cause.rs`): an
// `impl core::borrow::Borrow<u64> for S` is accepted by its header now that the
// path resolves, and `.n` reads the stored value. The same row used to be the
// `impl`-site half of the `Borrow` refusal, so it keeps the `impl` header as its
// only mention of the trait — a `use` here would exercise the import site its
// sibling already covers.
// ---
struct S {
    n: u64,
}

impl core::borrow::Borrow<u64> for S {
    fn borrow(&self) -> &u64 {
        &self.n
    }
}

fn main() {
    println!("{}", S { n: 1 }.n);
}
