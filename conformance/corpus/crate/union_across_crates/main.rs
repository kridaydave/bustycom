// kind = "pass"
// stdout = "5 8\n"
// exit = 0
//
// A `pub union` crosses as a union. `meta_struct_of` answered `None` for one and
// the withheld walk only covered types *outside* the kept set, which a union was
// inside — so an exported union left no trace in the image at all and a dependent
// met `E0432` for a type the crate exports, the sentence
// `docs/dependency-metadata.md` itself calls the worst answer available.
//
// The read is in an `unsafe` block because that is what a union field read is;
// the size is 8 because every field of a union starts at offset 0.
// ---
fn main() {
    let bits = helper::Bits { whole: 5 };
    println!("{} {}", unsafe { bits.half }, core::mem::size_of::<helper::Bits>());
}
