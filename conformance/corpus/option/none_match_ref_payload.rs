// kind = "pass"
// stdout = "3 9\n"
// exit = 0
//
// `match` over `Option<&u8>` — the tag-beside-an-address shape — with a `None` arm
// and a `Some` arm: the two arms cover the option, and `None` is the tag rather than
// a catch-all binding. Both directions are here: `Some(x)` binds the reference and
// derefs it, `None` is what a match with no `Some` would leave uncovered.
// ---
fn main() {
    let b: u8 = 3;
    let some: Option<&u8> = Some(&b);
    let none: Option<&u8> = None;
    let a = match some {
        Some(x) => *x,
        None => 0,
    };
    let c = match none {
        Some(x) => *x,
        None => 9,
    };
    println!("{} {}", a, c);
}
