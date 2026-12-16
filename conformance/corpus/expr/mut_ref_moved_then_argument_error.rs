// kind = "error"
// code = "E0382"
//
// The read that reborrows still needs a binding that is there: `let a = r;` takes
// the exclusive borrow, so the `bump(r)` after it is rustc's E0382 — a reborrow
// borrows through the old claim, it does not bring one back. `bump(a)` in between
// is legal and says nothing about `r`.
// ---
fn bump(r: &mut i64) {
    *r += 1;
}

fn main() {
    let mut n = 1i64;
    let r = &mut n;
    let a = r;
    bump(a);
    bump(r);
    println!("{}", *a);
}
