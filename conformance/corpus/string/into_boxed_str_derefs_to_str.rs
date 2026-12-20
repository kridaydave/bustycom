// kind = "pass"
// stdout = "a view\n"
// exit = 0
//
// `Box<str>` derefs to `str`: a `&Box<str>` coerces to `&str`, reading the same two
// words the box is, so the borrowed view prints as the text.
// ---
fn main() {
    let text = String::from("a view");
    let boxed = text.into_boxed_str();
    let view: &str = &boxed;
    println!("{}", view);
}
