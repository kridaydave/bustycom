// kind = "error"
// code = "E0433"
//
// `pub(super)` on a field of an item at the crate root: there is no parent
// module, and rustc refuses the keyword rather than the field.
// ---
struct S {
    pub(super) a: i32,
}

fn main() {
    let s = S { a: 1 };
    println!("{}", s.a);
}
