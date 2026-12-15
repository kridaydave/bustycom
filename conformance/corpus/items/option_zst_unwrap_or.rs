// kind = "pass"
// stdout = "0 0\n"
// exit = 0
// ---
// `unwrap_or` on an `Option<Z>` picks between two payloads of no bytes, which is no
// instruction at all: a `select` over `{}` has nothing to choose and no value to
// name. Both arms are exercised — a populated option and an empty one — because a
// fix that answered only one of them would still read zero here only if the other
// arm were never compiled.
struct Marker;

fn main() {
    let some: Option<Marker> = Some(Marker);
    let none: Option<Marker> = None;
    let first = some.unwrap_or(Marker);
    let second = none.unwrap_or(Marker);
    println!("{} {}", std::mem::size_of_val(&first), std::mem::size_of_val(&second));
}
