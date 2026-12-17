// kind = "error"
// code = "E0109"
//
// A turbofish on a binding: rustc's `type arguments are not allowed on local
// variable`. Read as a value is the plainest form of the shape, and this build
// accepted it before the guard — it answered `3`, which is the wrong value for a
// program rustc refuses.
// ---
fn main() {
    let f = 3;
    let g = f::<u8>;
    println!("{}", g);
}
