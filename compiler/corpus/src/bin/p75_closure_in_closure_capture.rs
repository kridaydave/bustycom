// A closure written inside a closure that reads the enclosing body's bindings:
// the parent's own local, its parameter, a binding the parent *captured* (a field
// of the parent's environment rather than a slot of its frame), and a name only
// the grandparent holds, which the parent captures in turn before the inner
// closure is built.
fn main() {
    let outer = 10i64;

    let by_local = |x: i64| {
        let shifted = x + 1;
        (0..6i64).any(|y| y == shifted)
    };
    println!("{}", by_local(2));

    let by_capture = move |x: i64| (0..20i64).any(|y| y == x + outer);
    println!("{}", by_capture(5));

    let by_grandparent = |x: i64| {
        let mid = |y: i64| (0..20i64).any(|z| z == y + outer);
        mid(x)
    };
    println!("{}", by_grandparent(3));

    let counts: Vec<Vec<i64>> = vec![vec![1, 5], vec![5, 5]];
    let hits = counts.iter().filter(|row| row.iter().any(|n| *n == 5)).count();
    println!("{}", hits);
}
