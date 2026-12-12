// kind = "pass"
// stdout = "\"hi\"\n7\n"
// exit = 0
//
// A spec's trailing spaces are not part of it: rustc reads `{:? }` as `{:?}` and
// `{:  }` as the empty spec, so a value prints exactly as `{}` prints it.
// Measured on rustc 1.99, the family is wider — `{:5 }` is `{:5}` and `{:#x }` is
// `{:#x}` too — but those two ask for a width and a radix this build still
// refuses as unprintable (`fmt/hex_refused.rs`), so only the forms whose bytes it
// prints today are pinned here.
// ---
fn main() {
    println!("{:? }", "hi");
    println!("{:  }", 7i64);
}
