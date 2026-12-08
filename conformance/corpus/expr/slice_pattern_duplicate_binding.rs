// kind = "error"
// code = "E0416"
//
// A slice pattern can bind the same name twice, and the second binding would
// quietly win — `[x, x]` printed the last element here while rustc
// refuses the shape as `E0416`. A binding, `Some(x)` and a payload bind one name
// each, so a slice element is the only place two can collide.
// ---
fn main() {
    let a = [1i64, 2];
    let [x, x] = a;
    println!("{x}");
}
