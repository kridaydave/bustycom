// kind = "pass"
// stdout = "Some(true)\nNone\ntrue true false\n"
// exit = 0
// ---
// `?` inside a closure whose return type comes from its caller's hint, and
// inside one that writes it. The hint case is the reason this exists:
// `Option::and_then`'s closure answers `Option<U>` for a `U` nothing has named
// yet, so the return slot is still a variable when the body's `?` is checked,
// and the operator has to be read against the type the tail settles rather than
// against a slot that is not one yet. The payload changes on the way through —
// `&str` in, `bool` out — which is the shape a payload comparison takes.
fn strip_dash(word: &str) -> Option<&str> {
    word.strip_prefix('-')
}

fn is_bare(word: &str) -> bool {
    !word.is_empty()
}

fn main() {
    let some = strip_dash("--x").and_then(|s| Some(is_bare(s.strip_prefix('-')?)));
    println!("{:?}", some);
    let none = strip_dash("-42").and_then(|s| Some(is_bare(s.strip_prefix('-')?)));
    println!("{:?}", none);
    let annotated = |s: Option<&str>| -> Option<bool> { Some(!s?.is_empty()) };
    println!(
        "{} {} {}",
        annotated(Some("ab")).unwrap_or(false),
        annotated(None).unwrap_or(true),
        annotated(Some("")).unwrap_or(false)
    );
}
