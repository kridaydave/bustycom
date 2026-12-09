// `str` by value is a type whose size nothing knows, and this build's `str` names
// the `&str` view: a field, a parameter or a binding of the bare type is refused
// by name rather than laid out as a word.
struct S {
    text: str,
}

fn main() {
    let s = S { text: "abc" };
    println!("{}", s.text.len());
}
