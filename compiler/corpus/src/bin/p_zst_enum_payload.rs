// A zero-sized payload in an enum variant: `Result<T, Unit>` where the error type is
// the unit struct rustc's `BorrowError` really is. The payload member is zero bytes
// wide and the tag is the whole of the value, which is what the layout already says;
// the width printed at the end is the one rustc prints, and `Option<Unit>` is one
// byte because its tag is. A zero-sized *struct* field stays refused — that member
// is a field of the struct's own layout, which is a different question.

enum Outcome<T, E> {
    Ok(T),
    Err(E),
}

struct Unit;

enum Flag {
    Set(Unit),
    Unset,
}

fn check(n: i32) -> Outcome<i32, Unit> {
    if n > 0 {
        Outcome::Ok(n)
    } else {
        Outcome::Err(Unit)
    }
}

fn flip() -> Flag {
    let f = Flag::Set(Unit);
    match f {
        Flag::Set(_) => Flag::Unset,
        Flag::Unset => Flag::Set(Unit),
    }
}

fn main() {
    match check(3) {
        Outcome::Ok(v) => println!("ok {}", v),
        Outcome::Err(_) => println!("err"),
    }
    match check(0) {
        Outcome::Ok(v) => println!("ok {}", v),
        Outcome::Err(_) => println!("err"),
    }
    match flip() {
        Flag::Set(_) => println!("set"),
        Flag::Unset => println!("unset"),
    }
    let o: Option<Unit> = Some(Unit);
    match o {
        Some(_) => println!("some"),
        None => println!("none"),
    }
}
