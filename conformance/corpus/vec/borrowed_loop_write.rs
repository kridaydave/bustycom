// kind = "error"
// code = "E0502"
//
// A write to a vector a live `for` is reading through `&v`: `push` can move the
// buffer the loop is walking, which is rustc's E0502 and, without the check, a read
// of memory `realloc` has already taken back.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    let mut total = 0;
    for x in &v {
        v.push(3);
        total = total + x;
    }
    println!("{}", total);
}
