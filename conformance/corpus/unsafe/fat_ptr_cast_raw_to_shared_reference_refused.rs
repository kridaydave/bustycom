// kind = "error"
// code = "E0605"
// ---
// The shared spelling of the same refusal (`fat_ptr_cast_raw_to_mut_reference_refused`),
// with the pointee renamed as well: the source is a raw pointer, so the target
// being a reference is enough to refuse it and the element types never come into
// it.
fn main() {
    let a: [u8; 2] = [1, 2];
    let p: *const [u8] = &a;
    let _s: &[u16] = p as &[u16];
}
