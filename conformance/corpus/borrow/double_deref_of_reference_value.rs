// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// `**w.val()`: a call returns `&&E` and two derefs read the value behind both
// references. syn writes `if let GenericParam::Lifetime(_) = **param.value()`.
// ---
enum E { A(u8), B }
struct Wrap<'a> { e: &'a E }
impl<'a> Wrap<'a> { fn val(&self) -> & &'a E { &self.e } }
fn main() {
    let e = E::B;
    let w = Wrap { e: &e };
    let yes = match **w.val() {
        E::B => true,
        _ => false,
    };
    println!("{}", yes);
}
