// kind = "error"
// code = "E0596"
// ---
// `ref mut` over a place whose binding is not `mut` is rustc's E0596: the borrow
// is a `&mut` of `s.a`, and nothing may take one through a binding that was never
// declared to allow a write. rustc's sentence names the field it is borrowing
// (`cannot borrow `s.a` as mutable, as `s` is not declared as mutable`), and this
// build names the binding the place starts at — the same code and the same rule,
// one word less precise, because the walk reports the local rather than the last
// projection.
//
// The code matters more than the wording here: a `ref mut` that gave out a shared
// borrow would compile this and write into the copy, which is the wrong answer
// with no diagnostic at all.
struct S {
    a: i32,
}

fn main() {
    let s = S { a: 1 };
    let S { a: ref mut x } = s;
    *x += 1;
    println!("{}", x);
}
