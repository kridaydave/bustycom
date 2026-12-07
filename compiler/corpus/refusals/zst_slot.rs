struct A;
struct B { a: A, n: i32 }
fn main() { let b = B { a: A, n: 1 }; println!("{}", b.n); }
