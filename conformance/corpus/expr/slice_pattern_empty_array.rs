// kind = "pass"
// stdout = "empty\n"
// exit = 0
//
// An array of length zero fixes a length like any other, so `[]` is irrefutable
// against `&a` and covers the only value `[i64; 0]` has. A zero-length array is
// why the borrowed length cannot be "a non-zero length": this build read the
// array's length as unknown when it was zero and refused both shapes until round
// five.
// ---
fn main() {
    let a = [0i64; 0];
    let [] = &a;
    match &a {
        [] => println!("empty"),
    }
}
