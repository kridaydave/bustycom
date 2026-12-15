// kind = "pass"
// stdout = "got ada\nb none\n"
// exit = 0
//
// TLDR: the two-word reference payload, `None` first: `Option<&str>` keeps a tag
// beside its fat pointer, so this shape was never the defect.
//
// The control that isolates what the wrong answer depended on. `Option<&u8>` and
// `Option<&str>` are both "a reference payload" to a reader, but only the first is
// the one-word `OptRef`: `&str` is two words and takes the tag-beside-payload
// layout, so `None` was already recognised there. Pinning both in the corpus is
// what makes the next report of "a `None` arm over a reference" separable into the
// shape that broke and the shape that never did.
// ---
fn main() {
    let a: Option<&str> = Some("ada");
    let b: Option<&str> = None;
    match a {
        None => println!("a none"),
        Some(x) => println!("got {}", x),
    }
    match b {
        None => println!("b none"),
        Some(x) => println!("got {}", x),
    }
}
