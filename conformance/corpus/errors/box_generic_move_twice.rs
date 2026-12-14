// kind = "error"
// code = "E0382"
//
// `(*b, *b)` on a `Box<T>` at an owning `T`: the first read moves the pointee out of
// the allocation, so the second is rustc's E0382. It is the row that keeps the
// owning read a *move*: a copy of the pointee's header would leave the box dropping
// a value the binding already owns, which is one buffer with two owners.
//
// The instantiation is `String` rather than a scalar on purpose. A scalar pointee is
// a copy this build may take twice — rustc refuses the body once, generically,
// whatever `T` is, and this build checks the body at each instantiation, so `(i64,
// i64)` is accepted where rustc refuses it. That laxness produces no wrong value
// (nothing owns anything), and the owning instantiation is the one where a second
// read would release one buffer twice, so the row pins that case.
// ---
fn dup<T>(b: Box<T>) -> (T, T) {
    (*b, *b)
}

fn main() {
    let (a, b) = dup(Box::new(String::from("x")));
    println!("{} {}", a, b);
}
