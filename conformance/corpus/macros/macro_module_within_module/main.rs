// kind = "pass"
// stdout = "11 11\n"
// exit = 0
//
// A module's items may be a file of their own, and its macro_rules definitions
// travel with them: `outer/mod.rs` writes `deep_val!` and declares `pub mod a;`,
// so `outer/a.rs` — and `outer/a/b.rs`, a module below that one — call it. The
// second definition, written in `outer/a.rs` below `deep_val!`, reaches `b.rs` and
// not the module that declares `a`; scope follows the `mod` declarations, one
// level at a time.
// ---
mod outer;

fn main() {
    println!("{} {}", outer::a::f(), outer::a::b::g());
}
