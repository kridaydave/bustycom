// kind = "pass"
// stdout = "true true\n1\n"
// exit = 0
// ---
//
// `slice::Iter` walks from both ends: `next_back` takes the last remaining
// element, and `next`, `next_back`, `len` and `as_slice` share its at/end range.
fn main() {
    let v = vec![1, 2, 3];
    let mut it = v.iter();
    println!("{} {}", it.next().is_some(), it.next_back().is_some());
    println!("{}", it.len());
}
