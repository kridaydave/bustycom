// kind = "refuse"
// code = "BUSTY002"
// stdout = "2\n"
// exit = 0
//
// A user `Deref` whose `Target` is the unsized `str`: `&*n` is a `&str` for rustc,
// the call handing back the view the impl builds. This build names no place of an
// unsized target, so the borrow is refused by name rather than lowered to the wrong
// width.
// ---
struct Name {
    text: &'static str,
}

impl std::ops::Deref for Name {
    type Target = str;

    fn deref(&self) -> &str {
        self.text
    }
}

fn main() {
    let n = Name { text: "hi" };
    let s = &*n;
    println!("{}", s.len());
}
