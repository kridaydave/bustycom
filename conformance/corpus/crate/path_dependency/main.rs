// kind = "pass"
// stdout = "7\n"
// exit = 0
// notes = "a `[dependencies] path` crate the case ships builds first and the binary reads it: the value comes from `helper`, so a build that dropped the dependency cannot print 7"
//
// The second crate is a manifest below the case root. A case that holds only the
// compiler's own FFI and containers can be told apart from one that links an rlib
// across a package boundary by the value it prints; the dependency is offline, so
// nothing outside the corpus is fetched.
// ---
fn main() {
    println!("{}", helper::VALUE);
}
