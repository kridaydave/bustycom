// kind = "pass"
// stdout = "Some(3) None\nNone None\n"
// exit = 0
//
// `o.take()` answers the value the option held and leaves `None` in its place, so
// a second call answers `None` rather than the payload again. The binding keeps
// its identity across both calls — one option in, one option out.
// ---
fn main() {
    let mut o: Option<i32> = Some(3);
    let t = o.take();
    println!("{:?} {:?}", t, o);
    let t2 = o.take();
    println!("{:?} {:?}", t2, o);
}
