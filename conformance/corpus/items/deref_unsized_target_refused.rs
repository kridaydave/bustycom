// kind = "refuse"
// code = "BUSTY002"
// stdout = "2\n"
// exit = 0
//
// A user `DerefMut` whose `Target` is the unsized `str`: `&mut *n` is a `&mut str` for
// rustc, a place the caller writes through. This build names no place of an unsized
// target — the `deref_mut` call hands back a reference, not storage — so the borrow is
// refused by name rather than lowered to the wrong width.
//
// The shared borrow of the same target, `&*n`, is a different shape and **is** built: its
// reference is the borrow itself, with no place projected from it
// (`deref_unsized_target_borrowed.rs` prints rustc's bytes for it). This case is the
// half that remains.
// ---
struct Name {
    text: String,
}

impl std::ops::Deref for Name {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

impl std::ops::DerefMut for Name {
    fn deref_mut(&mut self) -> &mut str {
        &mut self.text
    }
}

fn main() {
    let mut n = Name { text: String::from("hi") };
    let s = &mut *n;
    println!("{}", s.len());
}
