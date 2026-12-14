// kind = "pass"
// stdout = "ok!\n"
// exit = 0
//
// A call into a dependency's own `fn` body: `shout` builds a `String` with a
// capacity, appends the argument and returns the buffer, so the object linked here
// is the dependency's code and not a stub, and the value comes back across the
// boundary that the call went over. The name the caller writes is the one the image
// carries and the symbol is the dependency's, which is what `unicode_ident::is_xid_start`
// needs from this build: a free function crosses the boundary where a method does
// not (`trait_method_across_crate`, the row beside this one).
// ---
fn main() {
    println!("{}", helper::shout("ok"));
}
