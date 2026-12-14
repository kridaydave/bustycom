// kind = "pass"
// stdout = "4 255\n16 0\n196 255\n3 3\n1 1\n-56 127\n-128 127\n-128 127\n-128 127\n0 18446744073709551615\n65535\n0\n1 4 8 16\n6 3 6\n"
// exit = 0
//
// `core::num::{Wrapping, Saturating}`: the same operands, two answers. `serde_core`
// serialises and deserialises both (`src/ser/impls.rs`: `self.0.serialize(..)`;
// `src/de/impls.rs`: `Ok(Saturating(v))`) and `clap_builder` writes both in impl
// headers (`src/builder/value_parser.rs`: `ValueParserFactory for
// std::num::Wrapping<T>` and for `Saturating<T>`).
//
// The operators are the reason the pair is one case. `Saturating(250u8) +
// Saturating(10u8)` is `255` and `Wrapping(250u8) + Wrapping(10u8)` is `4`, on the
// same two operands, and the rows below pin both answers for `+ - * / %` and for a
// negative `Neg`. A wrapper whose `Add` was wired to the other's arithmetic fails a
// row here rather than passing the case.
//
//   - `250 + 10`, `10 - 250`, `250 * 10` on `u8`: `4 255`, `16 0`, `196 255`;
//   - `7 / 2` and `7 % 3`, where the two agree only because nothing overflows;
//   - `100 + 100` on `i8` (`-56 127`), `-(-128)` (`-128 127`), `-128 / -1`
//     (`-128 127`, the one division that has no answer in the width) and the two
//     ends of the signed range;
//   - `u64::MAX + 1` (`0 18446744073709551615`) and `0 - 1` on `u16` (`65535 0`);
//   - each wrapper is one integer wide, so a field added or a niche guessed moves
//     a `size_of`;
//   - `Wrapping(3u32) + Wrapping(3u32)` reuses one binding twice: the operators take
//     `self` by value, so a wrapper that was not `Copy` would not compile this line.
// ---
use std::num::{Saturating, Wrapping};

fn main() {
    let (a, b) = (250u8, 10u8);
    println!("{} {}", (Wrapping(a) + Wrapping(b)).0, (Saturating(a) + Saturating(b)).0);
    println!("{} {}", (Wrapping(b) - Wrapping(a)).0, (Saturating(b) - Saturating(a)).0);
    println!("{} {}", (Wrapping(a) * Wrapping(b)).0, (Saturating(a) * Saturating(b)).0);
    println!("{} {}", (Wrapping(7u8) / Wrapping(2u8)).0, (Saturating(7u8) / Saturating(2u8)).0);
    println!("{} {}", (Wrapping(7u8) % Wrapping(3u8)).0, (Saturating(7u8) % Saturating(3u8)).0);

    let (x, y) = (100i8, 100i8);
    println!("{} {}", (Wrapping(x) + Wrapping(y)).0, (Saturating(x) + Saturating(y)).0);
    println!("{} {}", (-Wrapping(-128i8)).0, (-Saturating(-128i8)).0);
    println!("{} {}", (Wrapping(-128i8) / Wrapping(-1i8)).0, (Saturating(-128i8) / Saturating(-1i8)).0);
    println!("{} {}", (Saturating(-128i8) - Saturating(1i8)).0, (Saturating(127i8) + Saturating(1i8)).0);

    println!("{} {}", (Wrapping(18446744073709551615u64) + Wrapping(1u64)).0, (Saturating(18446744073709551615u64) + Saturating(1u64)).0);
    println!("{}", (Wrapping(0u16) - Wrapping(1u16)).0);
    println!("{}", (Saturating(0u16) - Saturating(1u16)).0);

    println!(
        "{} {} {} {}",
        core::mem::size_of::<Wrapping<u8>>(),
        core::mem::size_of::<Wrapping<u32>>(),
        core::mem::size_of::<Saturating<u64>>(),
        core::mem::size_of::<Saturating<u128>>()
    );
    let reused = Wrapping(3u32);
    let twice = reused + reused;
    println!("{} {} {}", twice.0, reused.0, (Saturating(3u32) + Saturating(3u32)).0);
}
