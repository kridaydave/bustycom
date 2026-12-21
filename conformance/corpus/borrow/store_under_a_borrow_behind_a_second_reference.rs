// kind = "error"
// code = "E0506"
//
// A store to a place a live borrow covers, where the borrow sits under one more
// `&`: `&&m` is `&(&m)`, and rustc's zone for the inner loan of `m` runs to the last
// read of `d`, which is the statement after the store. E0506 names the store, not
// the borrow. The borrow is shared, so the mutation itself would have been the only
// unsoundness here — and this build ran it.
// ---
fn main() {
    let mut m = 1u8;
    let d = &&m;
    m += 1;
    println!("{}", d);
}
