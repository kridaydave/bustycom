// kind = "error"
// code = "E0692"
//
// `align(16)` is a promise about the same layout transparency has already fixed to
// the field's, and rustc refuses the pair rather than choosing: E0692. The check
// reads every `repr` on the item, so the two hints may sit in one attribute or in
// two and are refused either way.
// ---
#[repr(transparent)]
#[repr(align(16))]
struct Aligned(u32);

fn main() {
    println!("{}", core::mem::size_of::<Aligned>());
}
