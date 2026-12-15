// kind = "pass"
// stdout = "a\nnone\nb\ninner none\n7\n"
// exit = 0
//
// `Option<T>`'s own `Clone`, which this build had no row for: `x.clone()` on an
// `Option` was `E0599 no method named clone`, so a `#[derive(Clone)]` over a
// field that is one (`clap_builder`'s `Arg::help_heading`, a
// `Option<Option<Str>>`) had nothing to reach and a plain `Option<String>` clone
// failed at the call.
//
// The row is `impl<T: Clone> Clone for Option<T>` in the floor, spliced only for
// a crate that writes `clone` or `Clone`, with `String`'s impl beside it because
// a bound is what `Option<String>: Clone` checks. Each arm prints a cloned value
// that a shared buffer would show: the payload of every clone here is a fresh
// `String`, and the `None`s keep their tags.
// ---
fn main() {
    let w: Option<String> = Some(String::from("a"));
    match w.clone() { Some(v) => println!("{}", v), None => println!("none") }
    let n: Option<String> = None;
    match n.clone() { Some(v) => println!("{}", v), None => println!("none") }
    let x: Option<Option<String>> = Some(Some(String::from("b")));
    let y = x.clone();
    match y { Some(Some(v)) => println!("{}", v), _ => println!("none") }
    let z: Option<String> = None;
    let w2: Option<Option<String>> = Some(z);
    match w2.clone() { Some(None) => println!("inner none"), _ => println!("other") }
    let c: Option<u8> = Some(7);
    match c.clone() { Some(v) => println!("{}", v), None => println!("none") }
}
