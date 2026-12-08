// kind = "pass"
// stdout = "100\n70\n10\n"
// exit = 0
//
// A vector indexes and slices through the machinery an array and a slice already
// use: `sum(&v)` coerces the vector to a slice, `&v[2..]` is a subslice of it, and
// both are checked against the vector's live length at run time.
// ---
fn sum(s: &[i64]) -> i64 {
    let mut total = 0;
    for x in s {
        total = total + x;
    }
    total
}

fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(10);
    v.push(20);
    v.push(30);
    v.push(41);
    v[3] = 40;
    println!("{}", sum(&v));
    println!("{}", sum(&v[2..]));
    println!("{}", sum(&v[..1]));
}
