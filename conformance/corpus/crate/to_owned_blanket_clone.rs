// kind = "pass"
// stdout = "x 7 ab 5\n"
// exit = 0
//
// `ToOwned` on a `&T` where `T: Clone`: rustc's blanket
// `impl<T: Clone> ToOwned for T`, whose `Owned` is `T` and whose body is that
// value's clone. Before this unit the prelude shipped `impl ToOwned for str`
// beside a hand-written `impl ToOwned for String`, so a `&T` receiver other than
// `str` was `E0599` — and `ToOwned` was not in scope at all without a `use`,
// because it is declared in the spliced `alloc` fragment, which `mark_floor`
// never walks. The blanket replaces the `String` row (as in rustc, where the two
// would overlap), so `String: ToOwned` holds through `String: Clone`.
//
// The boundary: a receiver this build clones only at its call — `Vec<u8>`, whose
// `Clone` is an element walk and not an impl row — is still refused, because the
// blanket's bound asks `Vec<u8>: Clone` as a question and nothing answers it. A
// *temporary* reference receiver (`(&s).to_owned()`) is refused for the same
// reason `(&s).clone()` answers `&String` here: this build has no clone of a
// value behind a temporary borrow.
// ---
fn clone_of<T: Clone>(t: &T) -> T {
    t.to_owned()
}

fn main() {
    let borrowed: String = "x".to_owned();
    let n: u8 = 7u8.to_owned();
    let s = String::from("ab");
    let r = &s;
    let copy: String = r.to_owned();
    let generic: u32 = clone_of(&5u32);
    println!("{} {} {} {}", borrowed, n, copy, generic);
}
