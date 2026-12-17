// kind = "pass"
// stdout = "5\n6\n3\n"
// exit = 0
//
// A blanket `Borrow<T>` bound on a type parameter, called at the argument lists
// rustc's three shipped impls answer: `Borrow<str>` and `Borrow<String>` on a
// `String` (`impl Borrow<str> for String` and the blanket
// `impl<T> Borrow<T> for T`), and `Borrow<[u8]>` on a `Vec<u8>`
// (`impl Borrow<[u8]> for Vec<u8>`). Before this unit two things failed here.
// The bound's own argument list was recorded as `&str` for the `str` in
// `Borrow<str>` — the trait declares that parameter `?Sized`, and the impl
// header path already read a written `str` as the pointee — so the call site
// asked `String: Borrow<&str>`, which no impl answers. And once two impls of
// `Borrow` were both candidates for the body's `b.borrow()`, the call was
// refused as ambiguous; the receiver's own bound is the instantiation rustc
// prefers, and it is what `receiver_bound_args` reads.
//
// The boundary: a `&str` argument (`measure(&"x")`) is still refused, because
// this build declares no `impl<T: ?Sized> Borrow<T> for &T`, so `&str:
// Borrow<str>` has no row to answer it.
// ---
use std::borrow::Borrow;

fn text_len<B: Borrow<str>>(b: B) -> usize {
    b.borrow().len()
}

fn owned_len<B: Borrow<String>>(b: B) -> usize {
    b.borrow().len()
}

fn bytes<B: Borrow<[u8]>>(b: B) -> usize {
    b.borrow().len()
}

fn main() {
    println!("{}", text_len(String::from("hello")));
    println!("{}", owned_len(String::from("worlds")));
    println!("{}", bytes(vec![1u8, 2, 3]));
}
