// kind = "error"
// code = "E0716"
//
// rustc's temporary-lifetime extension is a rule about a `let` initialiser and
// nothing else: a `let` keeps the temporaries its initialiser borrows alive until
// the end of the block, an assignment keeps them alive only until the end of its
// own statement. So `r = &make();` leaves `r` pointing at a slot the statement
// releases, and the first later read of `r` is a read of freed storage — rustc's
// E0716, "temporary value dropped while borrowed".
//
// This build used to accept the shape. It printed `3` and `0` here — the integer
// field still read the released slot's bytes, and the `String` handle the release
// had already emptied read a length of zero — which is a plausible answer with no
// crash and no valgrind complaint, so no lane could see it. The `let` spelling of
// this program is legal and stays so: `let r = &make();` extends the temporary to
// the block (`temporary_lifetime_extension_through_wrappers` pins that), and moving
// the extension into the assignment position would compile this case instead of
// refusing it.
// ---
struct A {
    n: i64,
    s: String,
}

fn make() -> A {
    A { n: 3, s: String::from("ab") }
}

fn main() {
    let mut r: &A;
    r = &make();
    println!("{}", r.n);
    println!("{}", r.s.len());
}
