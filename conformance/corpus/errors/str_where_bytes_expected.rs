// kind = "error"
// code = "E0308"
//
// A `&str` is not a `&[u8]`. `h(s)` with `h(_: &[u8])` is rustc's E0308 because
// neither type is a coercion of the other; this build re-typed the `&str` as a
// byte slice at the parameter, which accepted the program and printed `bytes`.
// The `impl AsRef<[u8]>` view a `String` gets is a different thing and stays.
// ---
fn h(_: &[u8]) {
    println!("bytes");
}

fn main() {
    let s: &str = "hi!";
    h(s);
}
