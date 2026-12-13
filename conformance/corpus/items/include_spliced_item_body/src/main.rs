// kind = "pass"
// stdout = "spliced body\n"
// exit = 0
//
// The other half of the rule, and the one a one-sided fix breaks: a function
// spliced out of `sub/items.rs` reads `include_str!("body.rs")` from beside *that*
// file. Splicing the list under the fragment's directory and restoring afterwards
// passes the crate-root cases above and fails this one, which is why the directory
// has to travel on the items the splice produced.
// ---
include!("sub/items.rs");

fn main() {
    println!("{}", text().trim());
}
