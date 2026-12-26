// kind = "pass"
// stdout = "1 Some(7) None\nSome(3)\n"
// exit = 0
//
// `core::option::IntoIter<T>`: the by-value walk over an `Option`, named and
// held rather than only produced. syn writes it as the `last` field of every
// punctuated iterator (`Pairs::last: option::IntoIter<&T>`) and steps it with
// `next`, counts it with `len`, and clones it. The name was refused as a path
// the floor does not declare, and `Option::into_iter()` answered the one-item
// vector everywhere; a position that names this type now gets the declared
// struct, and an open position keeps the materialisation it always had.
// ---
fn main() {
    let x: Option<u8> = Some(7);
    let mut it: core::option::IntoIter<u8> = x.into_iter();
    println!("{} {:?} {:?}", it.len(), it.next(), it.next());
    let y: core::option::IntoIter<u8> = Some(3u8).into_iter();
    let mut c = y.clone();
    println!("{:?}", c.next());
}
