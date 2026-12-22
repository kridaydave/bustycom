// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// TLDR: `std::collections::BTreeMap::new()` — the constructor written through the
// module that carries the type — is the same constructor the imported name is.
//
// The five container tables read exactly two callee segments, so a qualified path
// was not one of the spellings they looked at: the call fell through to the path
// walk, which found the struct and no associated item, and answered `E0599 no
// function or associated item named `new` found for struct `BTreeMap``. rustc
// compiles the line. The alias spelling that landed in #1716 was answered while
// the direct name, written this way, was not.
//
// The table now resolves every segment before the constructor's name as a type, so
// the qualified path, an imported name, and a `type` alias are one answer.
// ---
fn main() {
    let m: std::collections::BTreeMap<&str, u8> = std::collections::BTreeMap::new();
    println!("{}", m.len());
}
