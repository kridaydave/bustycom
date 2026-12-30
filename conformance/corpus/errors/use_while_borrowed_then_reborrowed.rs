// kind = "error"
// code = "E0503"
//
// A mutable borrow that is later reborrowed stays live over the intervening
// read. rustc refuses the read; the borrow checker must not drop it when the
// read is consumed in a trial check.
// ---
struct S { n: i32 }
fn touch(r: &mut S) { r.n += 1; }
fn main() {
    let mut s = S { n: 1 };
    let mut r = &mut s;
    touch(r);
    let x = s.n;
    println!("{x}");
    let r2 = &mut r;
    touch(r2);
}
