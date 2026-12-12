// kind = "pass"
// stdout = "ok 3\nerr\nunset\nsome\n8 1\n"
// exit = 0
//
// A zero-sized payload in an enum variant. `Outcome<T, Unit>` is `Result<T,
// BorrowError>`'s shape and `Option<Unit>` is the same question in the prelude's
// `Option`: the payload member is zero bytes wide and the tag is the whole value.
// The two widths printed at the end are rustc's own (8 for the enum, 1 for the
// option), so a layout that gave the empty payload a byte would disagree here.
// ---
use core::mem::size_of;

struct Unit;

enum Flag {
    Set(Unit),
    Unset,
}

enum Outcome<T, E> {
    Ok(T),
    Err(E),
}

fn check(n: i32) -> Outcome<i32, Unit> {
    if n > 0 {
        Outcome::Ok(n)
    } else {
        Outcome::Err(Unit)
    }
}

fn labelled() -> Flag {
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
    match labelled() {
        Flag::Set(_) => println!("set"),
        Flag::Unset => println!("unset"),
    }
    let o: Option<Unit> = Some(Unit);
    match o {
        Some(_) => println!("some"),
        None => println!("none"),
    }
    println!("{} {}", size_of::<Outcome<i32, Unit>>(), size_of::<Option<Unit>>());
}
