// kind = "error"
// code = "E0573"
//
// A constant written where a type belongs: rustc's "cannot find type `C` in this
// scope", with a note that a constant named `C` exists in another namespace. The
// code is the point — a name that exists in the value namespace and nowhere else
// is not the E0425 an undeclared type gets, and a signature that answers E0425
// for it tells the reader the wrong thing about their own crate.
// ---
const C: u8 = 1;

fn f(_x: C) {}

fn main() {
    f(0);
}
