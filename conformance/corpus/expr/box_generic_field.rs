// kind = "pass"
// stdout = "7 2\n1 3\n8\n"
// exit = 0
//
// A `Box<T>` field on a generic struct: the pointee is the parameter, and the
// instantiation is what the allocation and every read are measured at. It was
// refused by name at `ty_of` ("a `Box` whose pointee is a generic argument") while
// the machinery behind it — a `Ty::Box` whose pointee row `subst_shape` rewrites —
// already existed, so this row is the whole unit's accept: three instantiations
// whose pointees have three different widths (8, 2 and 16 bytes) rather than one
// repeated width, because a box built at the wrong pointee prints a value from bytes
// that are not its own.
//
// `size_of::<Holder<i64>>()` is the first word read: the holder is one address
// whatever `T` is, and a layout that answered the pointee's width here would print
// 8 for `Holder<i64>` only by accident.
//
// The last read moves the pointee out of a box reached through a field, which is
// the same cut the owning case makes: `P`'s two words are copied out and the box's
// slot is emptied, so the holder's own glue frees the block once.
// ---
struct P {
    a: i64,
    b: i64,
}

struct Holder<T> {
    v: Box<T>,
}

impl<T> Holder<T> {
    fn new(v: T) -> Self {
        Holder { v: Box::new(v) }
    }
}

fn main() {
    let a = Holder::new(7i64);
    let b = Holder::new(2u16);
    let c = Holder::new(P { a: 1, b: 3 });
    println!("{} {}", *a.v, *b.v);
    let p = *c.v;
    println!("{} {}", p.a, p.b);
    println!("{}", core::mem::size_of::<Holder<i64>>());
}
