// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `&*b` borrows the value the box owns: the address handed out is the heap's, and
// a field read through it reads the boxed struct.
// ---
struct Value {
    n: i64,
}

fn main() {
    let b = Box::new(Value { n: 7 });
    let r = &*b;
    println!("{}", r.n);
}
