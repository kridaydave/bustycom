// A zero-sized marker field: the layout gives it the slot `()` gets and no bytes,
// so the struct keeps the size and alignment of its real field. This was a
// refusal ("a field of the zero-sized type `A`") until markers were placed the
// way the unit type is.
struct A;
struct B { a: A, n: i32 }
fn main() { let b = B { a: A, n: 1 }; println!("{}", b.n); }
