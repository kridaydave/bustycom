// kind = "pass"
// stdout = "eq=true\nne=true\nnone-ne=true\nboth-none=true\nwrapped=rustc 1\nmissing=none\nfirst=left\ntwo=right\n"
// exit = 0
//
// `Option<&str>` is a payload type this build gained with `split`: it compares by
// tag and then by payload, and `?` on it returns the caller's `None`, which is the
// shape a build script's version probe is written in.
// ---
fn pick(text: &str) -> Option<&str> {
    let mut pieces = text.split('.');
    let head = pieces.next()?;
    if pieces.next().is_none() {
        return None;
    }
    Some(head)
}

fn main() {
    let mut pieces = "rustc 1.96.1".split('.');
    let head = pieces.next();
    println!("eq={}", head == Some("rustc 1"));
    println!("ne={}", head != Some("rustc 2"));
    println!("none-ne={}", pieces.next() != Some("right"));
    let mut empty = "".split(',');
    println!("both-none={}", empty.next() != None);
    match pick("rustc 1.96.1") {
        Some(text) => println!("wrapped={}", text),
        None => println!("wrapped=none"),
    }
    match pick("single") {
        Some(text) => println!("missing={}", text),
        None => println!("missing=none"),
    }
    // The second segment of a two-part string, through the same `?`.
    let mut pair = "left.right".split('.');
    let first = pair.next().unwrap();
    println!("first={}", first);
    match pair.next() {
        Some(second) => println!("two={}", second),
        None => println!("two=none"),
    }
}
