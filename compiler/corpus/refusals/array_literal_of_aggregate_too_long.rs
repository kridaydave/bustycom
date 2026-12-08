// A literal composes the same way a written type does: two elements of 40000
// are 80000 to the backend, and the count of elements is 2.
struct P {
    a: [i64; 40000],
}

fn main() {
    let ps = [P { a: [1; 40000] }, P { a: [2; 40000] }];
    println!("{}", ps.len());
}
