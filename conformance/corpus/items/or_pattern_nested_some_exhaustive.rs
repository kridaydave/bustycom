// kind = "pass"
// stdout = "1 1 0\n"
// exit = 0
//
// A nested or-pattern with no `_` arm: `Some(E::A | E::B)` is every value of
// `Option<E>` whose tag is `Some`, because `E` has exactly those two variants, so
// the arm plus `None` covers the type. The exhaustiveness walk has to agree with
// the runtime tests here — counting the nested arm as covering `Some` when it does
// not is a `match` that falls through and dies.
// ---
enum E {
    A,
    B,
}

fn value(o: Option<E>) -> i32 {
    match o {
        Some(E::A | E::B) => 1,
        None => 0,
    }
}

fn main() {
    println!("{} {} {}", value(Some(E::A)), value(Some(E::B)), value(None));
}
