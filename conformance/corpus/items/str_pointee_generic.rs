// kind = "pass"
// stdout = "7\n7\n7\n"
// exit = 0
// ---
// `T = str`. A `&T` parameter takes a `&str` only when `T` is allowed to be
// unsized — `str` is a type here now, not a second spelling of `&str` — so the
// call binds `T` to the pointee and the reference is rebuilt from the `&` the
// parameter was written with. Before this the borrow was read as the reference
// itself, which left `&{generic}` and `&str` as two types that could not meet.
// The three calls are the same binding reached three ways: inferred from a
// `&str` value, inferred from a `&String`, and written as `need::<str>`.
fn need<T: ?Sized>(x: &T) -> usize {
    let _ = x;
    7
}

fn main() {
    let s = String::from("x");
    println!("{}", need(s.as_str()));
    println!("{}", need::<str>(s.as_str()));
    println!("{}", need(&s));
}
