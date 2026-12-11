// kind = "pass"
// stdout = "[1]\n[2]\n"
// exit = 0
//
// `#[macro_use] mod macros;` brings the module's macro into the parent scope
// from that item on, and into a sibling module declared after it: `user`
// calls `escape!` though the definition sits in its own file — anstyle's
// layout, whose cross-file macro this build refused by name until the
// attribute imported the definition into the parent scope.
// ---
#[macro_use]
mod macros;

mod user;

fn main() {
    println!("{}", user::render());
    println!("{}", escape!("2"));
}
