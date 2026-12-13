// kind = "error"
// code = "E0308"
//
// The other side of the same coercion: a borrow of a number where a `&str` is
// wanted. rustc refuses it (`expected &str, found &i32`) and so does this build —
// the reference a `&str` position accepts is a `String`'s or a text type's, and
// keeping the referent must not make every reference acceptable.
// ---
fn need(x: &str) -> usize {
    x.len()
}

fn main() {
    let n = 5i32;
    println!("{}", need(&n));
}
