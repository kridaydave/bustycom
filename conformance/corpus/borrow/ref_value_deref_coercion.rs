// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// a `&&T` method answer coerces to `&T` at a call argument
// ---
struct Seg { s: String }
struct Pair<T, P> { v: T, p: P }
impl<T, P> Pair<T, P> {
    fn value(&self) -> &T { &self.v }
}
fn take(x: &Seg) -> usize { x.s.len() }
fn main() {
    let seg = Seg { s: String::from("abc") };
    let p: Pair<&Seg, u8> = Pair { v: &seg, p: 0 };
    println!("{}", take(p.value()));
}
