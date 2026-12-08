// A reference to a primitive is a type: a parameter, a return, a `&mut` write
// through the caller's binding, and a struct field borrowed out of a place. The
// bindings are annotated because a borrow of a place whose type is still inferred
// is refused by name (docs/busty-compiler-architecture.md).
struct Pair {
    a: u8,
    b: bool,
}

fn peek(value: &i64) -> i64 {
    *value
}

fn bump(value: &mut i64) {
    *value = *value + 1;
}

fn borrow_a(p: &Pair) -> &u8 {
    &p.a
}

fn main() {
    let x: i64 = 41;
    let mut y: i64 = 41;
    bump(&mut y);
    let pair = Pair { a: 4, b: true };
    let a: &u8 = borrow_a(&pair);
    println!("{} {} {} {}", peek(&x), y, *a, pair.b);
}
