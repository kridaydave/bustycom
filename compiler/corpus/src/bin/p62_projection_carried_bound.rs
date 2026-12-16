// A trait's own body is written over its *declaration*, not over any one impl:
// checked at `F64`, `bits: Self::SigType` is a `u32` local, and the `Into` that
// settles `.into()` survives only in the declaration — `type SigType: UInt` with
// `trait UInt: Into<u64>`. Read off the settled local the call is a method lookup
// on `u32`, which has no row; read off the declared type it is the one conversion
// the declaration promises. The shift chain is the shape a float decoder writes,
// and a bare `bits.into()` is the same declaration with no operator in front of it.
//
// `Pair` and `order` are the same rule with two of everything: each projection, and
// each parameter, names its own target, and `order` writes its parameters in the
// opposite order to its bounds, so the target is read from the value's declaration
// and never from a position in the list. The crate's own `From` impls scale and
// negate, so a target taken from the wrong declaration changes the printed value
// rather than only the type.
use std::ops::{Shl, Shr};

pub trait UInt: Copy + Into<u64> + Shl<u8, Output = Self> + Shr<i32, Output = Self> {}

impl UInt for u32 {}

pub trait Float: Sized {
    type SigType: UInt;
    const NUM_SIG_BITS: i32 = 9;

    fn get_exp(bits: Self::SigType) -> i64 {
        (bits << 1u8 >> (Self::NUM_SIG_BITS + 1)).into() as i64
    }

    fn widen(bits: Self::SigType) -> u64 {
        bits.into()
    }
}

struct F64;

impl Float for F64 {
    type SigType = u32;
}

struct Triple(u32);

impl From<Triple> for u64 {
    fn from(value: Triple) -> u64 {
        value.0 as u64 * 3
    }
}

trait TripleInto: Into<u64> {}

impl TripleInto for Triple {}

struct Negate(i32);

impl From<Negate> for i64 {
    fn from(value: Negate) -> i64 {
        -(value.0 as i64)
    }
}

trait NegateInto: Into<i64> {}

impl NegateInto for Negate {}

trait Pair: Sized {
    type Left: TripleInto;
    type Right: NegateInto;

    fn split(left: Self::Left, right: Self::Right) -> i64 {
        let scaled = left.into() as i64;
        let negated = right.into();
        scaled + negated
    }
}

struct Two;

impl Pair for Two {
    type Left = Triple;
    type Right = Negate;
}

fn order<T: TripleInto, U: NegateInto>(right: U, left: T) -> i64 {
    let negated = right.into();
    let scaled = left.into() as i64;
    scaled + negated
}

fn main() {
    println!("{}", F64::get_exp(1u32 << 20));
    println!("{}", F64::widen(300u32));
    println!("{}", Two::split(Triple(5), Negate(2)));
    println!("{}", order(Negate(4), Triple(6)));
}
