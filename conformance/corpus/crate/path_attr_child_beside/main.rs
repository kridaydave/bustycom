// kind = "pass"
// stdout = "77\n"
// exit = 0
//
// The children of a module a `#[path]` named: the root loads `x/impl.rs` as module
// `x`, which puts `x` in `x/`, so the `pub mod y;` inside `impl.rs` is `x/y.rs` — the
// directory that file is in, not a directory named after its stem (`x/impl/y.rs`,
// where a by-name module file's children would go). The case ships no file at the
// wrong name, so a wrong resolution finds nothing.
// ---
#[path = "x/impl.rs"]
mod x;

fn main() {
    println!("{}", x::y::value());
}
