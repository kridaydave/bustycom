// kind = "pass"
// stdout = "1\n"
// exit = 101
//
// An index at the live length, not the capacity: the check is against `len`, so a
// vector with room for four and one element panics on `v[1]` and exits 101 as
// rustc's does.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::with_capacity(4);
    v.push(1);
    println!("{}", v[0]);
    println!("{}", v[1]);
}
