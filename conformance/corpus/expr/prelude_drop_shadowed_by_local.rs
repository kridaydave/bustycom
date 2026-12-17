// kind = "error"
// code = "E0618"
//
// A local named `drop` shadows the prelude's, exactly as it shadows any other
// name: `drop(3)` is then a call of an integer, which is rustc's E0618. A build
// that resolved the prelude function ahead of the binding would release a `u8`
// here and print an answer rustc never prints.
// ---
fn main() {
    let drop = 3u8;
    let got = drop(3u8);
    println!("{} {}", got, drop);
}
