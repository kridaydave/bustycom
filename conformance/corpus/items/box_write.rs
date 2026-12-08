// kind = "pass"
// stdout = "5\n9\n4\n"
// exit = 0
//
// Writing through a box: `&mut *b` borrows the value on the heap and an
// assignment through `*b` replaces it. Both need the binding to be `mut`, exactly
// as rustc requires.
// ---
struct Counter {
    n: i64,
}

fn main() {
    let mut b = Box::new(Counter { n: 1 });
    let r = &mut *b;
    r.n = 5;
    println!("{}", b.n);
    *b = Counter { n: 9 };
    println!("{}", b.n);
    b.n = 4;
    println!("{}", b.n);
}
