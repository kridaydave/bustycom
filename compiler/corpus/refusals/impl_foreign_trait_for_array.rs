// `Copy` is a trait of the shipped floor and an array is never defined in this
// crate, so no type in the impl's sequence is local: rustc's E0117. The subject's
// *shape* is what the unsized refusal beside this one judges; this one is coherence.
impl Copy for [u8; 4] {}

fn main() {
    let a = [1u8; 4];
    println!("{}", a[0]);
}
