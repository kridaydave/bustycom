// kind = "pass"
// stdout = "int 42 bool true str hi\n-5 false \"q\\\"t\"\nnonewline\n"
// exit = 0
//
// The primitives a format string can render: integers by width and sign, `bool`,
// and a `&str` through both `{}` and `{:?}`, the second quoted and escaped the way
// Rust's Debug for `str` is. `{{`/`}}` are literal braces.
// ---
fn main() {
    println!("int {} bool {} str {}", 42, true, "hi");
    println!("{:?} {:?} {:?}", -5, false, "q\"t");
    print!("no");
    println!("newline");
}
