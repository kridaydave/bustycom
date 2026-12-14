// kind = "pass"
// stdout = "moved\n"
// exit = 0
//
// The owning instantiation, in a file of its own: `unwrap<T>(b: Box<T>) -> T { *b }`
// at `T` instantiated at `String`. This is the row the whole unit turns on, and it was a **silent
// wrong program**, not a refusal: the deref-of-box decision asked `is_copy_ty`, which
// answers "copy" for `String` and `Vec`, so the text header was copied out of the
// allocation while the box still dropped the pointee — one buffer with two owners.
// The program printed freed text and aborted in `free`.
//
// It shares its program with nothing else because the thing it tests is a drop: a
// neighbouring statement that frees the same buffer would let a broken arm pass.
// `T` is instantiated at exactly one owning type, and the printed text is the value
// the allocation held, so a copy-out that freed it early cannot print it.
// ---
fn unwrap<T>(b: Box<T>) -> T {
    *b
}

fn main() {
    let s = unwrap(Box::new(String::from("moved")));
    println!("{}", s);
}
