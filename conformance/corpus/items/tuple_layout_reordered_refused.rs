// kind = "refuse"
// code = "BUSTY002"
// phrase = "a tuple's elements are stored in declaration order in this build"
// stdout = "16\n16 16\n"
// exit = 0
//
// A tuple is a `repr(Rust)` struct whose fields are numbered, so rustc reorders
// its elements by alignment too: `(u8, u64, u16)` is 16 bytes there and 24 in
// declaration order. This build lays a tuple out in declaration order and reads
// it back the same way, so the program is consistent — and the only place the
// difference shows is the number `size_of` answers, which is a number rustc never
// gives. The call is refused by name instead, with the reason, while a tuple whose
// two orders agree (`(u8, u64)` is 16 either way, and the pattern arm of this case
// is a struct, which this build does reorder) is answered as rustc answers it.
//
// The refusal is what keeps a tuple's stride out of a program: an array or a `Vec`
// of a reordered tuple is strided by this build's own layout, so nothing observable
// disagrees until `size_of` prints it.
// ---
fn main() {
    println!("{}", core::mem::size_of::<(u8, u64)>());
    let padded = (0u8, 0u64);
    println!("{} {}", core::mem::size_of_val(&padded), core::mem::size_of::<(u8, u64, u16)>());
}
