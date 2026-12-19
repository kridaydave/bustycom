// kind = "pass"
// stdout = "3\n7\n"
// exit = 0
//
// The two shapes the E0716 rule must not take with it. `&3u32` is a value built
// only from a literal, so rustc *promotes* it into read-only data and the
// reference is `'static`: assigning it keeps working after the statement ends.
// `&n` borrows a place, so nothing dies with the statement either. A rule that
// refused every borrow written on the right of an assignment would refuse both,
// and both are ordinary rustc programs.
// ---
fn main() {
    let mut r: &u32;
    r = &3u32;
    println!("{}", r);
    let n = 7u32;
    r = &n;
    println!("{}", r);
}
