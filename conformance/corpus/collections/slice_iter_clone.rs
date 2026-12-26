// kind = "pass"
// stdout = "true\n"
// exit = 0
// ---
//
// `slice::Iter` is `Clone` (clap_builder derives `Clone` on `IdsRef` holding one).
// A cloned walk starts at the same cursor and steps independently.
fn main() {
    let v = vec![1, 2];
    let it = v.iter();
    let mut cloned = it.clone();
    println!("{}", cloned.next().is_some());
}
