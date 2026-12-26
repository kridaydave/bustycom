// kind = "pass"
// stdout = "3 3\n"
// exit = 0
// ---
//
// `size_hint` on a materialised `Map` adaptor sequence: clap_builder's
// `RawOccurrences` field stores a `Map` and forwards `size_hint` to it.
fn main() {
    let v = vec![1, 2, 3];
    let hint = v.iter().map(|x| *x).size_hint();
    println!("{} {}", hint.0, hint.1.unwrap());
}
