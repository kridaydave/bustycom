// kind = "pass"
// stdout = "7\n"
// exit = 0
// notes = "the crate the case declares with `helper = { path = \"helper\" }` is built first, and its `[lib] path = \"src/lib.rs\"` resolves inside the staged copy of it: the value printed comes from that crate"
//
// The second crate is a manifest below the case root, reached by the root's
// `[dependencies] path` entry. Its own manifest names its library at `src/lib.rs`,
// which is a path relative to the second crate and not to the case, so a staging that
// dropped the directory would not build at all.
// ---
fn main() {
    println!("{}", helper::VALUE);
}
