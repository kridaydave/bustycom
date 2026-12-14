// kind = "pass"
// stdout = "9 4 0\n2\n-7 0 6\n1 100\ntrue 300\n200 0\n1 2 1 16\n"
// exit = 0
//
// `core::num::NonZero*`'s method surface: the bit reads a crate calls on a wrapper
// as it calls them on the integer. `serde_core` names all twelve members
// (`src/ser/impls.rs`, `nonzero_integers!`; `src/de/impls.rs`,
// `impl<'de> Deserialize<'de> for num::NonZeroI8` with `Self::Value::new(v)`), and
// `proc-macro2`'s literal escaper keeps the byte half of an escape in a
// `NonZeroU8` and reads it back with `get()`
// (`src/rustc_literal_escaper.rs`).
//
// The members are one transcription, so what this case pins is the *shape*: every
// member has `new`, `new_unchecked`, `get`, `leading_zeros`, `trailing_zeros` and
// `count_ones`, and each of those is the integer's own method. A member that drifted
// a width or dropped a method moves a row.
//
//   - an unsigned byte's value and its zeros, and a signed one's — `leading_zeros`
//     on `-7i8` is `0`, which is the check that the bit reads go to the integer and
//     not to a truncated copy of it;
//   - a 128-bit member reads its own width: `1 << 100` has one bit set and a
//     hundred trailing zeros;
//   - zero is not in the type, and a value wider than a byte survives (`300`);
//   - each wrapper is its integer's size, four widths over, so a layout padded by
//     this build moves a column.
// ---
use core::num::{NonZeroI8, NonZeroU128, NonZeroU16, NonZeroU8};

fn main() {
    let byte = NonZeroU8::new(9u8).unwrap();
    println!("{} {} {}", byte.get(), byte.leading_zeros(), byte.trailing_zeros());
    println!("{}", byte.count_ones());
    let signed = NonZeroI8::new(-7i8).unwrap();
    println!("{} {} {}", signed.get(), signed.leading_zeros(), signed.count_ones());
    let wide = NonZeroU128::new(1u128 << 100).unwrap();
    println!("{} {}", wide.count_ones(), wide.trailing_zeros());
    println!("{} {}", NonZeroU16::new(0u16).is_none(), NonZeroU16::new(300u16).unwrap().get());
    let unchecked = unsafe { NonZeroU8::new_unchecked(200) };
    println!("{} {}", unchecked.get(), unchecked.leading_zeros());
    println!(
        "{} {} {} {}",
        core::mem::size_of::<NonZeroU8>(),
        core::mem::size_of::<NonZeroU16>(),
        core::mem::size_of::<NonZeroI8>(),
        core::mem::size_of::<NonZeroU128>()
    );
}
