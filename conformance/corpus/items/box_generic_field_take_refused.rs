// kind = "refuse"
// code = "BUSTY002"
// phrase = "moving a value out of a box reached through a field or another box"
// stdout = "x\n"
// exit = 0
//
// Moving the pointee out of a box reached through a *field* — `*self.v` where `self`
// is taken by value. rustc allows it (the holder is consumed, so the box is this
// body's to give away); this build has no per-field move state for a parameter, so
// taking the pointee leaves the holder's glue freeing and dropping the box again.
// Refused by name rather than answered with a copy: the pointee here is a `String`,
// and copying its header while the box keeps ownership is one buffer with two owners.
//
// This row used to *pass* — wrong — because the refusal hung on `is_copy_ty`, which
// called a `String` copyable. The instantiation is owning on purpose: at a `Copy`
// pointee the same program is a harmless copy of scalars, and it is accepted.
// ---
struct Holder<T> {
    v: Box<T>,
}

impl<T> Holder<T> {
    fn into_inner(self) -> T {
        *self.v
    }
}

fn main() {
    let h = Holder { v: Box::new(String::from("x")) };
    println!("{}", h.into_inner());
}
