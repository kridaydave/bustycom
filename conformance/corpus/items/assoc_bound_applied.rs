// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A bound on an associated type that names the instantiation *and* what that
// instantiation's own associated type must be: serde writes it three times, and
// `type Out: Seq<'de, E, Error bound to Self::Error>` is the shape of all three
// (`type Variant: VariantAccess<'de, ...>` in `EnumAccess`,
// `type Deserializer: Deserializer<'de, ...>` in `IntoDeserializer`,
// `type SerializeSeq: SerializeSeq<...>` in
// `Serializer`).
//
// An impl of it owes both halves. `S` binds `Out` to `Num`, which implements
// `Seq<'de, u8>` and binds `Error` to the impl's own `u8`; the call through
// `Self::Out` is what proves the row was read rather than dropped — `s.make()`
// answers `Num` and `Num::step` answers the `u8` the bound promised.
// ---
use std::fmt;

trait Seq<'de, E> {
    type Error: fmt::Debug;
    fn step(&self) -> E;
}

trait Broken<'de, E> {
    type Out: Seq<'de, E, Error = Self::Error>;
    type Error: fmt::Debug;
    fn make(&self) -> Self::Out;
}

struct Num;

impl<'de> Seq<'de, u8> for Num {
    type Error = u8;
    fn step(&self) -> u8 {
        7
    }
}

struct S;

impl<'de> Broken<'de, u8> for S {
    type Out = Num;
    type Error = u8;
    fn make(&self) -> Num {
        Num
    }
}

fn main() {
    let s = S;
    println!("{}", s.make().step());
}
