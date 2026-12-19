// kind = "pass"
// stdout = "[#]attr\n"
// exit = 0
//
// The same `Token![#]` field type as `type_macro_field.rs`, written in a **module
// file of its own** — the shape `syn` actually uses (`mod attr;` in `lib.rs`, the
// `ast_struct!` declarations in `attr.rs`).
//
// This is the case that proves the expansion's *scope*: a pass over the finished
// item tree resolves the definition against whatever scope the walk ended in, so it
// covers the crate root and misses every module. Running the expansion per item,
// inside the walk, is what makes `Token!` resolve in `attr.rs` where it is used.
//
// A single-file version of this program passes under either design, which is why
// the two-file spelling is the one worth pinning.
// ---
mod attr;

fn main() {
    let attribute = attr::Attribute { pound_token: attr::Pound, name: "attr" };
    println!("{}", attribute.render());
}
