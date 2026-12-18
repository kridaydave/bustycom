// kind = "error"
// code = "E0133"
//
// An `unsafe fn` reached through its type crosses the same way a free function
// does, by the same absent field: a `method` record had no unsafety either, so
// `Handle::raw` in a dependency was a safe method in the dependent.
// ---
fn main() {
    let handle = helper::Handle(3);
    println!("{}", handle.raw());
}
