// kind = "pass"
// stdout = "true\n200\n0\n"
// exit = 0
//
// `core::num::NonZeroU8` is the byte-sized non-zero wrapper, and `proc-macro2`'s
// vendored literal escaper demands it: `src/rustc_literal_escaper.rs` writes
// `use core::num::NonZeroU8;`, keeps the byte half of an escape in
// `MixedUnit::HighByte(NonZeroU8)`, builds it with `NonZeroU8::new(byte)` and
// reads it back with `get()`.
//
// The three answers are the type's contract as the escaper uses it: zero is not a
// `NonZeroU8` (`new` answers `None`), a non-zero byte survives the round trip
// (`get`), and `leading_zeros` is the integer's own. rustc's niche optimisation
// is not claimed — this is a plain struct over a `u8`, one byte wide, and
// `compiler/corpus/README.md` names that.
// ---
use core::num::NonZeroU8;

fn main() {
    println!("{}", NonZeroU8::new(0u8).is_none());
    let b = NonZeroU8::new(200u8).unwrap();
    println!("{}", b.get());
    println!("{}", b.leading_zeros());
}
