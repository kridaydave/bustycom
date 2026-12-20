// kind = "pass"
// stdout = "x\n"
// exit = 0
//
// Moving the pointee out of a box reached through a *field* — `*self.v` where `self`
// is taken by value. rustc allows it (the holder is consumed, so the box is this
// body's to give away); this build refused it by name, having no per-field move
// state for a parameter, and answered with a copy nowhere: the pointee here is a
// `String`, and copying its header while the box keeps ownership is one buffer with
// two owners.
//
// The per-field state is here now (`typeck, mir: `&mut Box<T>` lends `&mut T`, and a
// box gives its value away through a field`): the box's own place decides that the
// move is this body's — `self` is consumed — the allocation is freed, and the
// parameter's release steps over the slot instead of freeing it again. The blanket
// `impl` is the shape that matters: the pointee's type is the instantiation's, not
// the declaration's.
//
// This row once *passed* — wrong — because the refusal hung on `is_copy_ty`, which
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
