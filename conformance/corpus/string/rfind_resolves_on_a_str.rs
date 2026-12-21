// kind = "pass"
// stdout = "Some(3)\n"
// exit = 0
//
// The `&str` spelling of the same witness: `"aéb".rfind('b')` is byte 3 under rustc
// and here (`é` is two bytes), printed as `Some(3)`; this pins that the borrowed
// receiver resolves too.
// ---
fn main() {
    let s: &str = "aéb";
    println!("{:?}", s.rfind('b'));
}
