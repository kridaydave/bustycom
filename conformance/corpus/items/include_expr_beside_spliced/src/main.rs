// kind = "pass"
// stdout = "spliced text\n"
// exit = 0
//
// The expression-position form of the case beside it: `include!("sub/frag.rs")`
// stands where a value is wanted, and the `include_str!("t.txt")` in that file
// resolves beside `sub/`, not beside the file that spliced it.
// ---
fn main() {
    println!("{}", include!("sub/frag.rs").trim());
}
