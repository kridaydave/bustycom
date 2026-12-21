// kind = "pass"
// stdout = "false true\ntrue false\nfalse true\nfalse true\n"
// exit = 0
//
// A comparison of two references to a reference is rustc's blanket
// `impl<A: ?Sized, B: ?Sized> PartialEq<&B> for &A where A: PartialEq<B>` asked
// twice: `&&a == &&b` is `&a == &b`, which is `a == b`. Only its bottom layer is
// an instruction, and every layer between is the pointee's own comparison.
//
// One of those pointees was the hole. A struct this crate declares is answered by
// the `(Ty::Ref, Ty::Ref)` arm of `comparison_call`, which reaches the struct's own
// `eq` — so `&&S == &&S` worked while `&&String` and `&&Vec` refused `E0277`. Those
// two are not a struct: the arm above them has no place to read, because a double
// borrow is the temporary a `TempRef` holds over the inner reference, and the second
// dereference reaches the `String`'s two words or the `Vec`'s three only through the
// place the inner borrow names. With that place — `*(&&v)` IS `&v` — the pair is
// answered at the layer below, and text is answered by the byte walk the kind table
// gives it.
//
// This is the shape `errors/`-free code writes when a chain hands back a reference
// and the caller compares two of them; it read as a type error on a program rustc
// prints from.
// ---
#[derive(PartialEq, PartialOrd)]
struct S(u8);

fn main() {
    let a = String::from("a");
    let b = String::from("b");
    println!("{} {}", &&a == &&b, &&a < &&b);
    let same_text = String::from("a");
    println!("{} {}", &&a == &&same_text, &&a != &&same_text);
    let v = vec![1i32];
    let w = vec![2i32];
    println!("{} {}", &&v == &&w, &&v < &&w);
    let s = S(1);
    let t = S(2);
    println!("{} {}", &&s == &&t, &&s < &&t);
}
