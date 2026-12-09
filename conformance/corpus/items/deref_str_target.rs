// kind = "pass"
// stdout = "2\n6\n"
// exit = 0
//
// A `Deref` impl whose `Target` binds the unsized `str`: `str` names a type
// without a `&` in front of it only there, because rustc's `Deref::Target` is
// `?Sized`. A `&Self::Target` in the `deref` signature is the block's own binding,
// and the call hands back the `&str` view.
// ---
use core::ops::Deref;

struct Name {
    text: [u8; 2],
}

impl Name {
    fn view(&self) -> &str {
        "ok"
    }
}

impl Deref for Name {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.view()
    }
}

fn length(s: &str) -> usize {
    s.len()
}

fn main() {
    let n = Name { text: [1, 2] };
    println!("{}", n.deref().len());
    println!("{}", length("tagged"));
}
