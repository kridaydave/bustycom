// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
// ---
// The `ref mut` form on a payload asks for a *mutable* borrow of the matched
// place, and the borrow a `ref` binding makes in this build is a shared one: the
// field's address, with nothing that writes back through it. Refusing it by name
// is the difference between a program that changes a value and one that changes a
// copy — the arm below is rustc's own mutable borrow of the box.
//
// The scrutinee is taken by value, as it has to be: edition 2024 refuses an
// explicit `ref` inside an implicitly-borrowing pattern, so a `match` over a
// `&mut Imp` is not the shape to refuse for this.
enum Imp<'a> {
    Borrowed(&'a [u8]),
    Owned(Box<[u8]>),
}

fn grow(mut imp: Imp<'_>) -> usize {
    match imp {
        Imp::Owned(ref mut x) => x.len(),
        Imp::Borrowed(b) => b.len(),
    }
}

fn main() {
    let raw: &[u8] = &[1u8, 2, 3];
    println!("{}", grow(Imp::Owned(Box::from(raw))));
}
