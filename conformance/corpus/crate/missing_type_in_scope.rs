// kind = "error"
// code = "E0425"
//
// A bare type name that nothing declares, in scope: the same `E0425` a
// qualified path gets, quoted against the module the name was looked for in.
// ---
fn area(w: i32, h: i32) -> i32 {
    w * h
}

fn scale(n: Nope) -> i32 {
    n
}

fn main() {
    println!("{}", area(2, 3));
}
