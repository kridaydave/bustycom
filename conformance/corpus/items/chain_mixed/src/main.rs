// kind = "pass"
// stdout = "body T-AB T-A\n\nroot T-ROOT\n"
// exit = 0
//
// Item and statement splices mixed three files deep, with a decoy beside every
// level: `main.rs` includes `a/items.rs` (item position), whose `show()` includes
// `b/body.rs` (statement position), whose text reads `t.rs`. Each relative path
// names the file beside the fragment that wrote it — `T-AB` in the body, `T-A` in
// `items.rs`'s own static, `T-ROOT` in the crate root. A statement splice that
// resolved inside its fragment but left the *item's* directory in force printed
// `body T-A T-A`: the fragment's own path followed the includer's directory, and
// nothing in a chain of one splice kind can see it.
// ---
include!("a/items.rs");

fn main() {
    show();
    println!("root {}", include_str!("t.rs").trim());
}
