// kind = "pass"
// stdout = "spliced text\n"
// exit = 0
//
// The `include_str!` is written in `sub/frag.rs`, which `include!` splices into
// `main.rs`, and `t.txt` sits beside each. `spliced text` is what rustc prints:
// the included file's text keeps the included file's spans, so a relative path in
// it names a file beside *it*. Reading the includer's `root text` is a silent
// wrong answer with no diagnostic, and this case is the pin on it.
// ---
fn main() {
    include!("sub/frag.rs");
}
