// A conversion named through a **declared** type — `UInt::from(1)`, `T::into(x)` —
// is a path call, not a method call, and the declaration is what promises it. The
// body holds the settled `u32` and the promise survives only in the parameter list:
// `trait Number: Copy + From<u8> + From<bool> + Into<u64>`. Read off the settled
// type, `U::from(1)`'s argument is an untyped literal and no table row answers it;
// read off the declaration, `From<u8>` is the one bound that takes it, which is
// rustc's answer. `zmij` writes exactly this as
// `let even = UInt::from(1) - (bin_sig & UInt::from(1))`.
//
// The projection spelling is the same rule one level out: `Self::Sig::into(bits)`
// and `T::into(x)` reach the target their bound names, and `Scaled`'s `From` impl
// multiplies by three so a target read from the wrong declaration changes the
// printed number rather than only the type.
use std::ops::{Add, BitAnd, Sub};

pub trait Number:
    Copy + From<u8> + From<bool> + Into<u64> + Add<Output = Self> + Sub<Output = Self> + BitAnd<Output = Self>
{
}

impl Number for u32 {}

impl Number for u64 {}

fn parity<U: Number>(bin_sig: U) -> u64 {
    let one = U::from(1);
    let even = one - (bin_sig & U::from(1));
    let flag = U::from(true);
    (even + flag).into()
}

struct Triple(u32);

impl From<Triple> for u64 {
    fn from(value: Triple) -> u64 {
        value.0 as u64 * 3
    }
}

trait Scaled: Into<u64> {}

impl Scaled for Triple {}

trait Float: Sized {
    type Sig: Scaled;

    fn scaled(bits: Self::Sig) -> u64 {
        Self::Sig::into(bits)
    }
}

struct F64;

impl Float for F64 {
    type Sig = Triple;
}

fn widen<T: Scaled>(bits: T) -> u64 {
    T::into(bits)
}

fn main() {
    println!("{}", parity(7u32));
    println!("{}", parity(6u64));
    println!("{}", F64::scaled(Triple(5)));
    println!("{}", widen(Triple(6)));
}
