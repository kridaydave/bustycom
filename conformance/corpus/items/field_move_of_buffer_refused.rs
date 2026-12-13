// kind = "pass"
// stdout = "nested 2\n"
// exit = 0
//
// `let i = o.inner;` where `Inner` holds a `String`: rustc moves the field out of
// `o`, zeroes the slot it came from and drops the rest of `o`. This was refused
// while the cut was not lowered (the copy and the parent both released the same
// text); BUST-273's cut landed, so the move is lowered and this is rustc's program.
// `let i = o.inner;` where `Inner` holds a `String`: rustc moves the field out of
// `o` and drops the rest of `o` without it. This build copies the field — the move
// of a struct's field is BUST-273's cut, which this build does not lower yet — so
// the new binding and the parent would both release the same text, and the release
// would be a double free rather than a leak.
//
// On master this compiled and leaked the text; with the field-release added
// (`struct_field_owns_buffer_drop`) it double-freed (`free(): double free detected
// in tcache 2`, rc 134), so the shape is refused by name instead. A field that
// holds a `String` or a `Vec` *directly* stays accepted, because this build's move
// empties the place it took the value from.

struct Inner {
    name: String,
}

struct Outer {
    inner: Inner,
    m: i64,
}

fn main() {
    let o = Outer { inner: Inner { name: String::from("nested") }, m: 2 };
    let i = o.inner;
    println!("{} {}", i.name, o.m);
}
