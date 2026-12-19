// kind = "error"
// code = "E0367"
// phrase = "`Drop` impl requires `T: Clone` but the struct it is implemented for does not"
//
// A `Drop` impl's promises have to be the type declaration's, *exactly*. The
// destructor runs at every instantiation the type admits, so an impl that asks
// for more than the declaration does is a destructor the compiler promised to a
// type that cannot satisfy it: `S { t: NoClone }` is a value `S<T>` admits, and
// this destructor would run at it. A *tighter* bound is the same refusal, and so
// is `impl<T: Clone + Copy> Drop for S<T: Clone>` — the bound the type does not
// declare is the one rustc names.
//
// The other direction is not E0367 but E0277 (`a bound the impl left out`), and
// `?Sized` is not compared at all: it relaxes a bound rather than promising one.
// `expr/generic_drop_impl.rs` pins the conforming impl, which must stay accepted.
// ---
struct S<T> {
    t: T,
}

impl<T: Clone> Drop for S<T> {
    fn drop(&mut self) {}
}

struct NoClone;

fn main() {
    let _s = S { t: NoClone };
}
