// kind = "pass"
// stdout = "7 9 8\n"
// exit = 0
//
// A closed instantiation named away from any call: a struct field and a function
// signature both say `Holder<u8>`, and the impl that binds `Buffer` is written
// above them. Field types are resolved while the declarations are read, before
// the impls that bind a projection are, so this is where a field naming a
// projection has to be substituted a second time rather than refused.
// ---
use std::mem::size_of;

trait Sealed {
    type Buffer;
}

impl Sealed for u8 {
    type Buffer = u64;
}

struct Holder<T: Sealed> {
    b: T::Buffer,
}

struct Wrapper {
    h: Holder<u8>,
}

fn take(h: Holder<u8>) -> u64 {
    h.b
}

fn main() {
    let w = Wrapper { h: Holder { b: 7u64 } };
    println!("{} {} {}", w.h.b, take(Holder { b: 9u64 }), size_of::<Holder<u8>>());
}
