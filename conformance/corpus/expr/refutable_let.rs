// kind = "error"
// code = "E0005"
//
// A pattern in a `let` that does not cover every value, with no `else` clause:
// rustc's "refutable pattern in local binding". This build refuses the same
// program under the same code rather than binding one arm and ignoring the rest.
// ---
fn main() {
    let data = [1i64, 2];
    let s: &[i64] = &data[..];
    let [a, b] = s;
    println!("{a} {b}");
}
