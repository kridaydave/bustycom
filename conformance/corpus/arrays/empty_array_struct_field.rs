// kind = "pass"
// stdout = "0 0\n"
// exit = 0
// ---
// A struct field's declared type is a position: `Holder { items: [] }` is a `[i32; 0]`
// field, and the literal nested one struct deeper reads the same way. The reader is
// a field access on a value built in another function, so the element survives the
// constructor and the return.
struct Holder {
    items: [i32; 0],
}

struct Outer {
    inner: Holder,
}

fn make() -> Outer {
    Outer { inner: Holder { items: [] } }
}

fn main() {
    let h = Holder { items: [] };
    let o = make();
    println!("{} {}", h.items.len(), o.inner.items.len());
}
