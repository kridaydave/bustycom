// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
// A `&mut self` receiver on `str`, called through a `&mut str`. `&mut str` is a
// type this build has now — the two words `&str` is, with the right to write them
// — so the impl is registered on `str` and both references to it find it. This
// case was a by-name refusal until the `str` pointee was modelled.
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
