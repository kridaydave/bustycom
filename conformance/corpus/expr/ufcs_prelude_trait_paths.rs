// kind = "pass"
// stdout = "0 hi yo abc\n"
// exit = 0
//
// Four prelude traits named as the qualifier of a call, with no `use` anywhere:
// `Default::default()` and `From::from` name no receiver, so the expected type
// settles `Self`; `Into::into` and `AsRef::as_ref` settle it from the argument.
// Every one of these was E0433 — "could not find `Default` in `the crate root`"
// — because the prelude put the trait's name in the bound and method positions
// and nowhere a path could reach.
// ---
fn main() {
    let n: u8 = Default::default();
    let s: String = From::from("hi");
    let t: String = Into::into("yo");
    let text = String::from("abc");
    let view: &str = AsRef::as_ref(&text);
    println!("{} {} {} {}", n, s, t, view);
}
