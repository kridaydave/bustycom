// kind = "pass"
// stdout = "true true\n1\n"
// exit = 0
// ---
//
// `slice::Iter` walks from both ends: `next_back` takes the last remaining
// element, and the `at`-free slice state is shared with `next` and `len`.
fn main() {
    let v = vec![1, 2, 3];
    let mut it = v.iter();
    println!("{} {}", it.next().is_some(), it.next_back().is_some());
    println!("{}", it.len());
}
