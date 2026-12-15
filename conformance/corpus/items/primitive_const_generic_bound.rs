// kind = "pass"
// stdout = "8 255 16 65535\n"
// exit = 0
// ---
//
// The same table through a generic parameter: a bound names the trait, the impl
// for each width supplies the value, and `T::BITS` at the call reads what that
// impl folded. The two impls are written two ways on purpose. `u8`'s says
// `u8::BITS` and `u8::MAX`, the direct spelling, and `u16`'s says `Self::BITS`
// and `Self::MAX` — inside an impl for a primitive, `Self` is the primitive, so
// the inherent constant is the value and not the trait constant the impl is
// writing (which would be the constant reading itself).
//
// The numbers differ per width — `u8` cannot print 16 and `u16` cannot print 8 —
// so an impl that answered from the wrong row fails a column, and the second
// column is one word past `u8`'s largest, which a build that read it as `i8`
// `-1` could not print.
trait Widths {
    const BITS: u32;
    const TOP: u128;
}

impl Widths for u8 {
    const BITS: u32 = u8::BITS;
    const TOP: u128 = u8::MAX as u128;
}

impl Widths for u16 {
    const BITS: u32 = Self::BITS;
    const TOP: u128 = Self::MAX as u128;
}

fn widths<T: Widths>(_: T) -> (u32, u128) {
    (T::BITS, T::TOP)
}

fn main() {
    let (a, b) = widths(0u8);
    let (c, d) = widths(0u16);
    println!("{} {} {} {}", a, b, c, d);
}
