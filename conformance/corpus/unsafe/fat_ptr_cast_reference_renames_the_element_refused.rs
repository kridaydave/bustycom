// kind = "error"
// code = "E0605"
// ---
// A *reference* may not rename its pointee, even to a type of the same width:
// `&[u8] as &[i8]` is E0605 in rustc. Only a raw pointer has the rename; the
// case beside this one (`fat_ptr_cast_raw_to_raw_renames_the_element`) is the
// same shape one spelling over, and it compiles in both compilers.
fn main() {
    let a: [u8; 2] = [1, 2];
    let r: &[u8] = &a;
    let _s: &[i8] = r as &[i8];
}
