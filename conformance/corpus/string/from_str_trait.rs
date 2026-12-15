// kind = "pass"
// stdout = "12 ab 7 4294967296\n"
// exit = 0
//
// `use core::str::FromStr;` and `u32::from_str(..)`: the trait and its impls were
// declared in the floor with bodies that read `Result` without importing it, so the
// import resolved, `parse` worked (it lowers by name) and the impl bodies were never
// checked — until the trait was named, at which point `<core>:1050` failed with
// `E0433: cannot find type Result`. A crate that imports `FromStr` is how seven of
// the distance tree's crates read a number out of text (`clap_builder`, `syn`,
// `serde_json`, `proc-macro2`, `serde`), so the case names the trait, calls it
// through a primitive, through `String`, and through the turbofish-free `parse`, and
// reads a value wider than 32 bits: a `from_str` that answered a truncated width
// prints the low digits of the last row.
// ---
use core::str::FromStr;

fn main() {
    let a = u32::from_str("12").unwrap();
    let b = String::from_str("ab").unwrap();
    let c: u16 = "7".parse().unwrap();
    let d = u64::from_str("4294967296").unwrap();
    println!("{} {} {} {}", a, b, c, d);
}
