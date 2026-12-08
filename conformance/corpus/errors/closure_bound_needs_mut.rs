// kind = "error"
// code = "E0596"
//
// A parameter bounded by `F: FnMut` is called through a mutable borrow whatever
// closure instantiates it: the bound, not the instantiation, is what asks for
// `mut`, so a closure that only reads is still refused here.
// ---
fn each<F: FnMut(i64) -> i64>(f: F) -> i64 {
    f(1)
}

fn main() {
    let k = 5i64;
    let add = |x: i64| x + k;
    println!("{}", each(add));
}
