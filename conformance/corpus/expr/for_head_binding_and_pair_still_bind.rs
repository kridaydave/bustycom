// kind = "pass"
// stdout = "55\n"
// exit = 0
//
// The heads this change must not touch: a bare name over an iterator, a pair
// destructured out of a vector, and a bare name over an array by value. Each
// binds, and the loop prints what rustc prints.
// ---
fn main() {
    let v = vec![(2i64, 3i64), (4, 5)];
    let mut total = 0i64;
    for x in v.iter() {
        total += x.0 + x.1;
    }
    for (a, b) in v {
        total += a * b;
    }
    let w = [7i64, 8];
    for n in w {
        total += n;
    }
    println!("{total}");
}
