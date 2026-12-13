// kind = "pass"
// stdout = "nested 2\n"
// exit = 0
// ---
// A field of an owning struct read out into a binding. rustc moves the field out
// of `o`, zeroes the slot it came from and drops the rest of `o`. This build
// refused it while that move was not lowered, because the copy and the parent both
// released the same text; BUST-273's cut landed, so the move is lowered and this
// is rustc's program.
//
// It stays here as the control for the refusals beside it: `element_owns_buffer_read_refused`
// and `index_write_owning_refused` are still walls, and this is the shape that stopped
// being one.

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
