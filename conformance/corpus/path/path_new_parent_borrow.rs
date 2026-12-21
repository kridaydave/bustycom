// kind = "pass"
// stdout = "parent(\"/a/b\")=Some(\"/a\")\nparent(\"/\")=<none>\nparent(\"a\")=Some(\"\")\nparent(\"\")=<none>\n"
// exit = 0
// notes = "`Path::new` over a literal, then `parent`, which answers rustc's borrowed `Option<&Path>`."
// ---
//
// `parent` is rustc's `Option<&Path>`: the text before the last component,
// borrowed from the path itself. This build answers the same borrow — a `&Path` is
// an address beside a length over the receiver's own bytes — so the answer of a
// temporary path is a view of a literal rather than of a dropped copy.
//
// A root has no parent and neither does the empty path; a path with no separator
// has the empty path as its parent, which rustc prints as `Some("")`. The empty
// string is a real answer here, not a missing one, so the case prints the
// `Option`'s inside rather than treating it as absent.
use std::path::Path;

fn main() {
    let cases = ["/a/b", "/", "a", ""];
    let mut i = 0;
    while i < cases.len() {
        let p = Path::new(cases[i]);
        match p.parent() {
            Some(parent) => println!("parent({:?})={:?}", cases[i], parent.to_str()),
            None => println!("parent({:?})=<none>", cases[i]),
        }
        i = i + 1;
    }
}
