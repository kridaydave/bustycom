// A `push` into a vector a live `for` is reading through `&v`: the growth can move
// the buffer the loop walks, which is rustc's E0502.
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    let mut total = 0;
    for x in &v {
        v.push(2);
        total = total + x;
    }
    println!("{}", total);
}
