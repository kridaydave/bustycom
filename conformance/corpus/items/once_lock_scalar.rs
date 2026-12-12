// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// TLDR: a `OnceLock<i32>` read back through `get().unwrap()` is an `i32`, and a
// scalar payload substitutes exactly as a declared struct's does.
//
// `get` answers `Option<__ptr<T>>` — the one-word tag-beside-address shape, whose
// pointee the instantiation substitutes. A substitution that handled only a
// declared struct left `OnceLock<i32>` answering an option *of a type parameter*,
// which printed here as `BUSTY002: formatting a {type parameter} with Display`
// while the struct form (`compiler/corpus/src/bin/sync_oncelock.rs`) printed its
// port. Five lines, no generics written by the program: the whole shape of the
// defect, which is why it is the case and not a comment in one.
// ---
use std::sync::OnceLock;

fn main() {
    let a: OnceLock<i32> = OnceLock::new();
    a.set(7);
    let v = a.get().unwrap();
    println!("{}", *v);
}
