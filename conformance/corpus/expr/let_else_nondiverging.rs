// kind = "error"
// code = "E0308"
//
// A `let`-`else` whose `else` block completes: rustc requires that block to be
// `!`, because falling through it would leave the binding unbound. The block
// prints and returns `()`, which is the mismatch rustc reports.
// ---
fn main() {
    let data = [1i64, 2];
    let s: &[i64] = &data[..];
    let [a, ..] = s else {
        println!("empty");
    };
    println!("{a}");
}
