// kind = "pass"
// stdout = "7 3 8 1\n"
// exit = 0
//
// A field whose type is an associated type of a *parameter*: `Holder<u8>` holds a
// `u64` and `Holder<u32>` a `u8`, so the two instantiations differ in size and no
// single layout answers for the template. The instantiation is what is laid out,
// from fields substituted through the projection, which is the wall this case
// used to pin: a refusal the compiler outgrew, promoted in place.
//
// The two sizes are what makes this a layout claim rather than a resolution one:
// a zero-byte `b` would still print its fields from offset 0, and only
// `size_of` says the `u64` buffer is eight bytes and the `u8` buffer one.
//
// `zmij` writes the same shape at `src/lib.rs:1132` — `struct DecDigits<Float:
// FloatTraits> { digits: Float::DecDigitsType, … }` — with two instantiations,
// `f32` and `f64`.
// ---
use std::mem::size_of;

trait Sealed {
    type Buffer;
}

impl Sealed for u8 {
    type Buffer = u64;
}

impl Sealed for u32 {
    type Buffer = u8;
}

struct Holder<T: Sealed> {
    b: T::Buffer,
}

fn main() {
    let wide: Holder<u8> = Holder { b: 7u64 };
    let narrow: Holder<u32> = Holder { b: 3u8 };
    println!("{} {} {} {}", wide.b, narrow.b, size_of::<Holder<u8>>(), size_of::<Holder<u32>>());
}
