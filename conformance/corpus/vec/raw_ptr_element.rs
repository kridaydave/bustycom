// kind = "pass"
// stdout = "2\n9\nnone\n2\n9\n7\n"
// exit = 0
//
// A raw pointer as a sequence element: `Vec<*const u8>` and `[*const u8; 2]`. The
// element is one word whose row in the store's pointee table is the `Ty::RawPtr`
// itself — `ElemTy::RawPtr` — so the slot is the address and not the byte it points
// at, and the sequence never claims the pointee.
//
// What one row buys, and what a survey of the two paths would not show: this vector
// and this array read their element through the *same* element, so both flip
// together. `v.push` and `v.len` (2), a `v.get` that answers the element's address
// and is dereferenced twice (9), a `v.get` past the end (none), and the array's own
// length and two indexed reads (2, 9, 7) — the values are rustc's, and they are the
// pointees' own bytes rather than the pointer's.
//
// The refusal this replaces named the shape: `a vector of `*const u8` (an element
// here is ...)` was `BUSTY002`, because an element had to be a type `ElemTy` could
// carry inline and a raw pointer's pointee is itself an element. `Vec<&u8>` is
// still refused: a borrow of a scalar is not a slot this build lays out, and that
// is a different row from this one.
// ---
fn main() {
    let a = 7u8;
    let b = 9u8;
    let p: *const u8 = &a;
    let q: *const u8 = &b;
    let mut v: Vec<*const u8> = Vec::new();
    v.push(p);
    v.push(q);
    println!("{}", v.len());
    match v.get(1) {
        Some(cell) => unsafe { println!("{}", *(*cell)) },
        None => println!("none"),
    }
    match v.get(2) {
        Some(_) => println!("some"),
        None => println!("none"),
    }
    let xs: [*const u8; 2] = [q, p];
    println!("{}", xs.len());
    unsafe {
        println!("{}", *xs[0]);
        println!("{}", *xs[1]);
    }
}
