// A literal that does not fit the type it landed in. rustc reports this with no
// code at all; this compiler gives it one so a build system can classify it.
fn main() {
    let x: i8 = 200;
    println!("{}", x);
}
