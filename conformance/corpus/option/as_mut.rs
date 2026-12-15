// kind = "pass"
// stdout = "9 Some(9)\n0\n"
// exit = 0
// ---
// `Option::as_mut` hands out the payload's address as a *mutable* view, so a write
// through it lands in the option: the first line prints the written value and then
// the option, which is what shows the write was not into a copy. The second line is
// the `None` arm, where no borrow is made at all.
fn main() {
    let mut o: Option<u8> = Some(5);
    let v = o.as_mut().map_or(0u8, |r| {
        *r = 9;
        *r
    });
    println!("{} {:?}", v, o);
    let mut n: Option<u8> = None;
    println!("{}", n.as_mut().map_or(0u8, |r| *r));
}
