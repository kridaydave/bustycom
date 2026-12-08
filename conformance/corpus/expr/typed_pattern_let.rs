// kind = "refuse"
// code = "BUSTY002"
// stdout = "1 2\n"
// exit = 0
//
// A type annotation on a binding pattern is the one part of the pattern layer
// that is not here: the pattern itself (`[x, y]`, `Some(x)`) is lowered, and the
// annotation is refused by name rather than checked and dropped. rustc runs both
// programs, so this is a `refuse` case and not an `error` one.
// ---
fn main() {
    let a = [1i64, 2];
    let [x, y]: [i64; 2] = a;
    println!("{x} {y}");
}
