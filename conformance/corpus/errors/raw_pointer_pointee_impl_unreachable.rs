// kind = "error"
// code = "E0599"
//
// The other direction, which the fix must not turn into an acceptance: an impl for
// the *pointee* is not reachable through a pointer to it. `u8: Tag` says nothing
// about `*const u8`, and rustc refuses `p.tag()` with E0599 — a raw pointer is a
// type of its own for method probing, the same rule `&T` got when a reference became
// a type of its own.
//
// Its sibling is `raw_pointer_trait_method`, where the impl really is on the pointer.
// ---
trait Tag {
    fn tag(self) -> usize;
}

impl Tag for u8 {
    fn tag(self) -> usize {
        1
    }
}

fn main() {
    let x = 5u8;
    let p: *const u8 = &x;
    println!("{}", p.tag());
}
