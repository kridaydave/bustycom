// kind = "pass"
// stdout = "42\n"
// exit = 0
// notes = "cargo's `--crate-type proc-macro` argv (`-C prefer-dynamic`, `--extern proc_macro`) is read whole, so a dependency declared `proc-macro = true` is built and the program above it still runs"
//
// Cargo compiles every `proc-macro = true` dependency through `RUSTC` as well, and
// it writes that crate's argv with two flags this build had no reader for: a `-C`
// flag with no value at all (`-C prefer-dynamic`, the link preference rustc takes
// bare) and `--extern proc_macro` naming the sysroot crate with no path, because
// rustc resolves that one inside its own sysroot. Either one missing means the
// derive crate is refused before a line of it is read, which is why `serde_derive`
// and `clap_derive` never reached their own source.
//
// The derive is declared and not invoked: expanding one needs the entry point a
// bustc-built dylib does not export yet (`host/bustc-abi`), and that is a separate
// surface from reading the argv this case is about.
// ---
fn main() {
    println!("{}", 6 * 7);
}
