// kind = "pass"
// stdout = "2\n"
// exit = 0
// ---
// A fat **raw** pointer renames its pointee at will: `*const [u8] as *const
// [u16]` keeps the address and the length word and changes only what a read
// through it means, which is rustc's `CastKind::PtrToPtr` and no unsizing. The
// length is the one the source had — two elements of `u8` are still two of
// `u16` to the metadata — and `&*q` reads it back as 2.
fn main() {
    let a: [u8; 2] = [1, 2];
    let p: *const [u8] = &a;
    let q: *const [u16] = p as *const [u16];
    let n = unsafe { (&*q).len() };
    println!("{}", n);
}
