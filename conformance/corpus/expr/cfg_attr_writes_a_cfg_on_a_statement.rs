// kind = "pass"
// stdout = "9 kept\n"
// exit = 0
//
// A `cfg_attr` on a statement that writes a `#[cfg]` is judged by it: the first
// statement's predicate holds and its `cfg(any())` does not, so the statement is
// not written — and it names a binding that does not exist, which is how a build
// that kept it fails loudly. The second is the same `cfg_attr` in the other
// direction, and the statement is compiled as it stands.
// ---
fn main() {
    #[cfg_attr(all(), cfg(any()))]
    let lo = missing_on_this_host;
    #[cfg_attr(all(), cfg(all()))]
    let lo = 9u32;
    println!("{} kept", lo);
}
