// kind = "pass"
// stdout = "true true true\n-7\n300\n1267650600228229401496703205376\n-1267650600228229401496703205376\ntrue true true true true true true true true\n9\n"
// exit = 0
//
// The nine `NonZero*` wrappers `core::num` had not declared: `NonZeroU16`,
// `NonZeroU32`, `NonZeroU128` and the six signed ones. `serde_core` names all
// twelve — `src/ser/impls.rs` lists them in `nonzero_integers!` and
// `src/de/impls.rs` writes `impl<'de> Deserialize<'de> for num::NonZeroI8` with
// `Self::Value::new(v)` in every visit arm — so each member is an import wall and
// a constructor wall of the same shape, and a missing one stops the compile of the
// whole crate rather than of one impl.
//
// The rows, each a distinct line of stdout so a single wrong answer moves one:
//   - zero is not in the type: `new(0)` answers `None` for a signed, an unsigned
//     and a 128-bit member;
//   - the sign survives the round trip (`-7`), and so does a width a `u8` or a
//     `u64` backing would have truncated (`300u16`, `1u128 << 100` and its
//     negative in `i128`);
//   - every wrapper is its integer's size, nine times over: rustc gives these
//     types the integer's layout through a niche, and a plain struct over the
//     integer is the same bytes, so `size_of` agreeing is the check that the
//     representation the niche sits in was not padded by this build. `Option` of
//     one is deliberately not measured: it is un-niched here (2 bytes where rustc
//     answers 1), which `compiler/corpus/README.md` states;
//   - `std::num`'s spelling and `core::num`'s are one type, not two: a
//     `std::num::NonZeroU16` is passed where a `core::num::NonZeroU16` is
//     expected.
// ---
use core::num::{NonZeroI128, NonZeroI8, NonZeroU128, NonZeroU16};
use std::num::NonZeroI64;

fn take_core(value: core::num::NonZeroU16) -> u16 {
    value.get()
}

fn main() {
    println!(
        "{} {} {}",
        NonZeroI8::new(0i8).is_none(),
        NonZeroU16::new(0u16).is_none(),
        NonZeroI128::new(0i128).is_none()
    );
    println!("{}", NonZeroI8::new(-7i8).unwrap().get());
    println!("{}", NonZeroU16::new(300u16).unwrap().get());
    println!("{}", NonZeroU128::new(1u128 << 100).unwrap().get());
    println!("{}", NonZeroI128::new(-(1i128 << 100)).unwrap().get());
    println!(
        "{} {} {} {} {} {} {} {} {}",
        core::mem::size_of::<NonZeroU16>() == core::mem::size_of::<u16>(),
        core::mem::size_of::<core::num::NonZeroU32>() == core::mem::size_of::<u32>(),
        core::mem::size_of::<NonZeroU128>() == core::mem::size_of::<u128>(),
        core::mem::size_of::<core::num::NonZeroI8>() == core::mem::size_of::<i8>(),
        core::mem::size_of::<core::num::NonZeroI16>() == core::mem::size_of::<i16>(),
        core::mem::size_of::<core::num::NonZeroI32>() == core::mem::size_of::<i32>(),
        core::mem::size_of::<NonZeroI64>() == core::mem::size_of::<i64>(),
        core::mem::size_of::<core::num::NonZeroI128>() == core::mem::size_of::<i128>(),
        core::mem::size_of::<core::num::NonZeroIsize>() == core::mem::size_of::<isize>()
    );
    println!("{}", take_core(std::num::NonZeroU16::new(9u16).unwrap()));
}
