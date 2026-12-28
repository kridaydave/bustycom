// kind = "pass"
// stdout = "abc\n"
// exit = 0
//
// a field of an owning `Index` output is borrowed where the output lies
// ---
use core::ops::Index;
struct Seg { ident: String }
struct Holder { segs: Vec<Seg> }
impl Index<usize> for Holder {
    type Output = Seg;
    fn index(&self, i: usize) -> &Seg { &self.segs[i] }
}
fn f(h: &Holder) -> Option<&String> {
    if h.segs.len() == 1 {
        Some(&h[0].ident)
    } else {
        None
    }
}
fn main() {
    let h = Holder { segs: vec![Seg { ident: String::from("abc") }] };
    println!("{}", f(&h).unwrap());
}
