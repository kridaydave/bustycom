// kind = "pass"
// stdout = "hello from Greeter\n"
// exit = 0
// notes = "a dependency declared `proc-macro = true` is built through `RUSTC` by cargo, and the derive it declares expands: the name printed is the one the macro read off the item's own tokens"
//
// The whole proc-macro path, with no dylib built by hand: cargo invokes `RUSTC`
// (this compiler) for the `decls` crate with `--crate-type proc-macro` and its own
// argv (`-C prefer-dynamic`, `--extern proc_macro`), links the `.so`, and then
// passes that artifact back to this compiler as `--extern decls=…so` for the binary.
// The declaration table is read out of the artifact, the expansion is called through
// the entry points the compiler generates into it, and the tokens it answers are
// parsed and compiled here.
//
// The derive reads the struct's name off its *input* token stream and answers with a
// `main` that prints it, so the line this program prints is evidence of the whole
// round trip rather than of a fixed string. The derive is named by path
// (`decls::Declared`) because rustc requires a macro to be in scope and this build
// reads a path through the extern prelude; a `use decls::Declared` would be the
// spelling rustc takes and this build does not.
// ---
#[derive(decls::Declared)]
struct Greeter;
