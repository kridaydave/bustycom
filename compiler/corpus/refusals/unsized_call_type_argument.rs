// `size_of::<[u8]>()`: `size_of` declares `T: Sized`, so a type argument with no
// size cannot be written — the written argument is the *call's* own here, which
// is what the sentence says. Beside it, `AsRef<T: ?Sized>::as_ref(&s)` writes
// the trait's argument and is a program rustc builds; the two are told apart by
// which declaration owns the list, so the sentence is only reached where it is
// true.

fn main() {
    let width = std::mem::size_of::<[u8]>();
    println!("{width}");
}
