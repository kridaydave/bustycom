// kind = "error"
// code = "E0530"
//
// A tuple struct keeps its name in the value namespace, so a `let` binding may not
// take it even without `mut`: rustc's `let bindings cannot shadow tuple structs`.
// ---
struct P(u8);

fn main() {
    let p = P(7);
    let P = p;
    println!("{:?}", p.0);
}
