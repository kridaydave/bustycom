// A generic that asks for a new instantiation of itself at every step has no last
// one. rustc stops at its recursion limit; this build stops at its own, with a code
// a build system can classify (BUSTY005) rather than by never finishing.
struct Wrap<T> { v: T }
fn f<T>(x: T) -> i64 { f(Wrap { v: x }) }
fn main() { println!("{}", f(1)); }
