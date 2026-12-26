// kind = "pass"
// stdout = "false hi 1\n"
// exit = 0
//
// `core::primitive::bool` and `core::primitive::str`: the module rustc re-exports
// the primitive types in, which syn's export.rs names in type aliases
// (`pub type bool = core::primitive::bool;`). The floor declares the module and
// the path answers the primitive its last segment spells.
// ---
pub type bool = core::primitive::bool;
pub type str = core::primitive::str;
pub type Byte = core::primitive::u8;

fn invert(x: bool) -> bool {
    !x
}

fn main() {
    let b: bool = true;
    let s: &str = "hi";
    println!("{} {} {}", invert(b), s, size_of::<Byte>());
}
