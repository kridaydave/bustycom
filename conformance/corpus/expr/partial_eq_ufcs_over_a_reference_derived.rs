// kind = "pass"
// stdout = "true false\n"
// exit = 0
//
// A crate's own type: its derived `PartialEq` is an impl row this build does carry,
// so this shape answered before the rule beside it — and must still answer, because
// the new arm is keyed on the subjects no row names and a struct is not one of them.
// ---
#[derive(PartialEq)]
struct Pair {
    a: u8,
    b: u8,
}

fn main() {
    println!("{} {}", PartialEq::eq(&Pair { a: 1, b: 2 }, &Pair { a: 1, b: 2 }), PartialEq::eq(&Pair { a: 1, b: 2 }, &Pair { a: 1, b: 3 }));
}
