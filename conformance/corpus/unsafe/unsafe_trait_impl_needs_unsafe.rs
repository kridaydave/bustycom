// kind = "error"
// code = "E0200"
//
// `unsafe trait` written in one crate: an `impl` of it that does not say
// `unsafe` is rustc's `E0200`. The declaration's `unsafe` was dropped by the
// parser, and the `impl` check asked only whether the trait was an *auto* trait
// (`Send`, `Sync`), so a trait a person wrote `unsafe` claimed nothing here and
// this program compiled and ran.
//
// The sibling `unsafe_trait_impl_runs.rs` is the same declaration written the way
// rustc asks, and it must keep passing: a check that refuses the `unsafe impl` too
// has refused the shape rather than the omission.
// ---
unsafe trait Blob {
    fn bytes(&self) -> i64;
}

struct S;

impl Blob for S {
    fn bytes(&self) -> i64 {
        1
    }
}

fn main() {
    println!("{}", Blob::bytes(&S));
}
