// kind = "pass"
// stdout = "8 8 16 16\n"
// exit = 0
//
// An array length folded from `size_of`: both of the types named here have a
// layout only after the fields are read, so the length asks for one that is not
// in the table yet. It is laid out on demand from the type's own fields, which is
// why the first length is a projection field's instantiation and the second is a
// plain struct: folding the absent row instead answered zero for both.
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

struct Plain {
    x: u64,
    y: u8,
}

struct FromInstantiation {
    a: [u8; size_of::<Holder<u8>>()],
}

struct FromPlain {
    a: [u8; size_of::<Plain>()],
}

fn main() {
    let i = FromInstantiation { a: [0u8; 8] };
    let p = FromPlain { a: [0u8; 16] };
    println!("{} {} {} {}", i.a.len(), size_of::<FromInstantiation>(), p.a.len(), size_of::<FromPlain>());
}
