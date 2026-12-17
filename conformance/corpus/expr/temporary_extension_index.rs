// kind = "pass"
// stdout = "5 9\nend\n"
// exit = 0
//
// The extension reaches an index projection: `&make()[i]` borrows one element of the
// temporary's slot, bounds checked against the slot's own length, and `&mut
// make()[0]` writes through that address into the same slot. Both are reads of
// storage that is still there after the statement, which is what rustc's rule
// promises and what the printing after the two bindings proves.
// ---
fn make() -> Vec<i64> {
    vec![4, 5, 6]
}

fn main() {
    let i = 1;
    let r = &make()[i];
    let m = &mut make()[0];
    *m = 9;
    println!("{} {}", r, *m);
    println!("end");
}
