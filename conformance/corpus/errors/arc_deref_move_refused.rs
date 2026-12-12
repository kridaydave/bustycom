// kind = "error"
// code = "E0507"
//
// Moving a heap payload out of a shared handle. Binding the string a starred read
// produces copies the pointer, the length and the capacity the `Arc` owns, which
// leaves two owners of one buffer and frees it twice. rustc refuses it with
// `E0507` ("cannot move out of an `Arc`"), and so does this case; a `Copy` payload
// such as `i64` is still a read, because a copy of it owns nothing.
// ---
fn main() {
    let a = std::sync::Arc::new(String::from("hi"));
    let s: String = *a;
    println!("{}", s);
}
