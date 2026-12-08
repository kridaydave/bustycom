// kind = "pass"
// stdout = "20\n9\n1\n0\n"
// exit = 0
// ---
// `get` reports an absent element instead of panicking: the option is empty past
// the end, and `unwrap_or` hands back the default it was given. The default is a
// borrow of a literal, which is a temporary of its own.
fn main() {
    let a = [10u8, 20];
    let s: &[u8] = &a;
    println!("{}", *s.get(1).unwrap_or(&9));
    println!("{}", *s.get(5).unwrap_or(&9));
    println!("{}", if s.get(0).is_some() { 1 } else { 0 });
    println!("{}", if s.get(5).is_none() { 0 } else { 1 });
}
