// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// The mirror of `unsafe_trait_impl_across_crates_refused`: the `unsafe impl` is
// the declaration rustc asks for, so the same dependency's `pub unsafe trait` has
// to accept it. A row that lost the trait's unsafety refused this spelling with
// `E0199` — a false refusal of the only way to implement a dependency's unsafe
// trait, and the half a `bytemuck`-shaped crate meets first.
// ---
struct S;

unsafe impl helper::Blob for S {
    fn bytes(&self) -> i64 {
        1
    }
}

fn main() {
    println!("{}", helper::Blob::bytes(&S));
}
