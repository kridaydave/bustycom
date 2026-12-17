// kind = "error"
// code = "E0425"
//
// The negative half of the prelude census: `drop` is in rustc's prelude, `forget`
// is not — it is `core::mem::forget` and reachable only through a path. A build
// that answered every free function of `core::mem` unqualified would compile this
// and leak the string, where rustc refuses the name.
// ---
fn main() {
    let s = String::from("x");
    forget(s);
    println!("after");
}
