// kind = "error"
// code = "E0382"
//
// `f()` on an `F: FnOnce` parameter moves the parameter, and the body is checked
// as the instantiation it became — whose closure may be `Copy` — so the move is
// the bound's, not the closure type's. A second call is a use of a moved value.
// ---
fn twice<F: FnOnce(i64) -> i64>(f: F) -> i64 {
    f(1) + f(2)
}

fn main() {
    let k = 5i64;
    let add = |x: i64| x + k;
    println!("{}", twice(add));
}
