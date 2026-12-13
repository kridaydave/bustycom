// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// A `&mut self` receiver on `str`. rustc accepts the impl and the call through a
// `&mut str`, but no `&mut str` value exists in this build — a parameter of that
// type, an ascription and a call argument are each refused by name — so an impl
// whose receiver is one could never be called. Refused where the receiver is
// written, rather than registered and then unusable at every call site.
// ---
trait Mk {
    fn mk(&mut self) -> usize;
}

impl Mk for str {
    fn mk(&mut self) -> usize {
        3
    }
}

fn main() {
    let mut s = String::from("ab");
    let r: &mut str = &mut s;
    println!("{}", r.mk());
}
