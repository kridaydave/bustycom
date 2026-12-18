// kind = "pass"
// stdout = "16 16\n"
// exit = 0
//
// `#[repr(align(16))]`: the alignment crosses with the type. The image had no
// field for one, so the writer *dropped* any type whose declared alignment
// exceeded its members' — and a dependent met `E0432 cannot find type` about a
// type its dependency exports, with a sentence that described the type's fields.
// ---
fn main() {
    println!(
        "{} {}",
        core::mem::size_of::<helper::Aligned>(),
        core::mem::align_of::<helper::Aligned>()
    );
}
