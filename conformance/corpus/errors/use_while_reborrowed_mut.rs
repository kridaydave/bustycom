// kind = "error"
// code = "E0503"
//
// A mutable reborrow keeps the original binding mutably borrowed until the
// reborrowing binding is last used. Reading a field of `s` while `r` is live is
// rustc's E0503, not a copy this build may admit.
// ---
struct S { n: i32 }
fn main() {
    let mut s = S { n: 1 };
    let r = &mut &mut s;
    let x = s.n;
    println!("{x}");
    let _ = r;
}
