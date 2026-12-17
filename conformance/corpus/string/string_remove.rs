// kind = "pass"
// stdout = "'a' \"éb\" 3\n'文' \"中!\" 4\n'y' \"x\"\n\"x\"\n"
// exit = 0
// ---
// `String::remove(at)`: the scalar at a byte offset taken out, the tail moved back
// over it, and the scalar answered.
fn main() {
    let mut s = String::from("a\u{e9}b");
    println!("{:?} {:?} {}", s.remove(0), s, s.len());
    let mut t = String::from("\u{4e2d}\u{6587}!");
    println!("{:?} {:?} {}", t.remove(3), t, t.len());
    let mut u = String::from("xy");
    println!("{:?} {:?}", u.remove(1), u);
    println!("{:?}", u);
}
