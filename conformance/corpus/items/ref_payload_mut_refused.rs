// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// TLDR: a `ref mut` payload binds a `&mut` to the matched field, so the arm
// answers `3` and a build that bound the payload by value or by a shared borrow
// would answer the same here — the difference is what a write through it reaches.
//
// The file keeps the name and the prose of the build that refused it: this was
// `BUSTY002`, "a `ref mut` binding (a mutable borrow of a matched place)", and the
// borrow lowering made the refusal unnecessary rather than moving the program.
// The scrutinee is taken by value, as it has to be: edition 2024 refuses an
// explicit `ref` inside an implicitly-borrowing pattern, so a `match` over a
// `&mut Imp` is a different shape.
//
// The two directions this case's category used to answer by refusing live beside
// it now: `pattern/ref_mut_binding.rs` is the write that reaches the field, and
// `pattern/ref_mut_temporary_refused.rs` is the temporary whose life this build
// cannot extend.
// ---
enum Imp<'a> {
    Borrowed(&'a [u8]),
    Owned(Box<[u8]>),
}

fn grow(mut imp: Imp<'_>) -> usize {
    match imp {
        Imp::Owned(ref mut x) => x.len(),
        Imp::Borrowed(b) => b.len(),
    }
}

fn main() {
    let raw: &[u8] = &[1u8, 2, 3];
    println!("{}", grow(Imp::Owned(Box::from(raw))));
}
