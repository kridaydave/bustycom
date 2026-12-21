// kind = "pass"
// stdout = "4 [0, 1, 1, 2]\n"
// exit = 0
//
// A `&mut` handed to a call and used again afterwards. `bump(r)` reborrows `*r` for
// the length of one call and returns it, so the same `r` may be passed a second time
// and used directly after — a loan whose region ends at the call is not a second
// exclusive borrow of what it reborrowed.
// ---
fn bump(v: &mut Vec<u8>) {
    v.push(1);
}
fn main() {
    let mut v = vec![0u8];
    let r = &mut v;
    bump(r);
    bump(r);
    r.push(2);
    println!("{} {:?}", r.len(), r);
}
