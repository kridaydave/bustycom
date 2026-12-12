// kind = "error"
// code = "E0277"
// ---
// `?` in a closure that returns something the operator cannot propagate out of.
// rustc reads the tail `v` as `&str` and refuses with the same code, naming the
// closure; this build names the closure's return type as well, because a reader
// who wrote the closure without a return type has to know which one it got.
fn main() {
    let f = |s: Option<&str>| {
        let v = s?;
        v
    };
    println!("{}", f(Some("x")));
}
