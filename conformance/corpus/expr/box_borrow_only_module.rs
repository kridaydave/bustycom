// kind = "pass"
// stdout = "4\nok\n"
// exit = 0
//
// A module that names a box-owning type without allocating, freeing or dropping
// anything itself: the accessor borrows the struct and reads through its box. The
// type's glue is still emitted here, so `free` has to be declared from the glue and
// not from what the body happens to do.
// ---
struct S {
    v: i64,
    b: Box<i64>,
}

fn peek(s: &S) -> i64 {
    *s.b
}

fn id(s: S) -> S {
    s
}

fn main() {
    let s = S { v: 1, b: Box::new(4) };
    println!("{}", peek(&s));
    let kept = id(S { v: 2, b: Box::new(5) });
    println!("ok");
}
