// `Saturating<T>`: the width rustc lays out for a wrapper over `u8`/`u32`/`u64`, its
// public field read through a blanket impl over the type parameter, and the `std` and
// `core` spellings proven to be one type. Every line is what rustc prints.

use std::num::Saturating;

trait Readable {
    fn read(&self) -> u8;
}

impl Readable for u8 {
    fn read(&self) -> u8 {
        *self
    }
}

impl<T: Readable> Readable for Saturating<T> {
    fn read(&self) -> u8 {
        self.0.read()
    }
}

fn take_core_spelling(value: core::num::Saturating<u16>) -> u16 {
    value.0
}

fn main() {
    println!("{} {} {}", core::mem::size_of::<Saturating<u8>>(), core::mem::size_of::<Saturating<u32>>(), core::mem::size_of::<Saturating<u64>>());
    let a = Saturating(250u8);
    println!("{} {}", a.0, a.read());
    println!("{}", take_core_spelling(Saturating(7u16)));
}
