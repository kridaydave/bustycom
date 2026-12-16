// kind = "error"
// code = "E0277"
// ---
// The same refusal for an exclusive borrow of a struct: the pointee's own `Copy`
// impl is irrelevant, because what the trait asks is whether the *reference* is
// `Copy`, and rustc's builtin reference impl covers only `&T`.
trait Num: Copy {}

struct S {
    n: u8,
}

impl Num for &'static mut S {}

fn main() {}
