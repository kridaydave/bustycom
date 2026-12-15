// kind = "refuse"
// code = "BUSTY002"
// stdout = "true\n"
// exit = 0
//
// `Some([1u8, 2u8])` is refused where the option is *built*: an `Option` of an
// array payload has no shape here. That is a separate wall from the comparison, and
// this case pins the refusal so a header note cannot be the only record of it — the
// first draft of the nested-order work claimed the shape was out of reach and it
// was reachable, and the comparison then panicked on a pair the admission predicate
// had let through.
// ---
fn main() {
    let a = Some([1u8, 2u8]);
    let b = Some([1u8, 3u8]);
    println!("{}", a < b);
}
