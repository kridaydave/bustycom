// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
//
// `Vec::push` through the `&mut Vec` that `last_mut().expect(..)` hands back:
// the receiver is a temporary reference, not a syntactic place.
fn main() {
    let mut v: Vec<Vec<i32>> = vec![vec![]];
    v.last_mut().expect("x").push(7);
    let first = &v[0];
    println!("{}", first.len());
}
