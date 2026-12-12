// kind = "error"
// code = "E0690"
//
// The rule is "one field that is not a **1-ZST**", not "one field with a size":
// `[u64; 0]` occupies no byte and still carries an alignment, so a transparent
// struct that holds one beside a sized field has two non-trivial fields in rustc,
// and the alignment it would bring is a promise transparency has already made.
// Measured against rustc 1.99 before this case was written.
// ---
#[repr(transparent)]
struct W(u8, [u64; 0]);

fn main() {
    println!("{}", core::mem::size_of::<W>());
}
