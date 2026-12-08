// kind = "pass"
// stdout = "12\n2\n"
// exit = 0
//
// `for x in v` moves the vector: each element moves into the binding and the
// buffer goes back to the allocator when the loop ends.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(3);
    v.push(4);
    v.push(5);
    let mut total = 0;
    for x in v {
        total = total + x;
    }
    println!("{}", total);
    let mut counts: Vec<i64> = Vec::new();
    counts.push(1);
    counts.push(2);
    let mut n = 0;
    for x in counts {
        n = n + 1;
    }
    println!("{}", n);
}
