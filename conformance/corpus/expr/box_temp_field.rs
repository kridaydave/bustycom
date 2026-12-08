// kind = "pass"
// stdout = "5\n2\n3\n"
// exit = 0
//
// A `Box` value that is not a local is read through all the same: `Box::new(P { .. }).x`
// materialises the box and reads the field out of the pointee, which is what rustc
// does. The allocation is released at the end of the read's statement.
// ---
struct P {
    x: i64,
}

fn mkb(n: i64) -> Box<P> {
    Box::new(P { x: n })
}

fn main() {
    println!("{}", Box::new(P { x: 5 }).x);
    println!("{}", mkb(2).x);
    let b: Box<i64> = Box::new(3);
    println!("{}", *b);
}
