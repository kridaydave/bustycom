// kind = "error"
// code = "E0690"
//
// A transparent struct promises the layout of a single field, so two fields with a
// size are two answers to the same question: rustc's E0690, in its words.
// ---
#[repr(transparent)]
struct Pair(u32, u64);

fn main() {
    println!("{}", core::mem::size_of::<Pair>());
}
