// kind = "pass"
// stdout = "'hello'\n5\nfalse\ntrue\ntrue\n'--long'\n"
// exit = 0
//
// A text receiver one reference in from the text: `words.first()` answers
// `Option<&&str>`, so the payload a `Some(w)` pattern binds is `&&str` — the
// `&str` pair behind one pointer. rustc's autoderef steps through that pointer
// before it finds `trim` on the text, and this build read the method off the
// text without taking the step: the checker recorded a `StrTrim` whose base was
// a `&&str`, and the native backend, asked for the two words a text is, refused
// the whole item as an internal error (`BUSTY001 … `trim` on a `&&str``) —
// reachable from a program rustc accepts, which is the worst class a
// build-green tree can carry. `output/textwrap/wrap_algorithms.rs:29` of
// clap_builder 4.6.10 is exactly this shape.
//
// The same step answers `len`, `is_empty`, `starts_with` and `find` on the
// shape, and a `&&str` parameter written out, which is the last line.
// ---
fn trim_of<'a>(w: &'a &'a str) -> &'a str {
    w.trim()
}
fn main() {
    let words: Vec<&str> = vec!["  hello  ", "   "];
    if let Some(w) = words.first() {
        println!("'{}'", w.trim());
        println!("{}", w.trim().len());
        println!("{}", w.trim().is_empty());
        println!("{}", w.starts_with(' '));
        println!("{}", w.find('h').is_some());
    }
    let flag = "--long";
    let borrowed: &str = flag;
    println!("'{}'", trim_of(&borrowed));
}
