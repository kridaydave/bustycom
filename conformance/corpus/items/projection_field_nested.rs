// kind = "pass"
// stdout = "1 7 2 3 4 5 9\n"
// exit = 0
//
// A projection field with neighbours on both sides, a second struct nesting the
// first, both instantiations, and the projection in a function's parameter and
// return type: the offsets are what the sizes have to agree about, so a field
// read out of each instantiation is the whole claim.
// ---
trait Sealed {
    type Buffer;
}

impl Sealed for u8 {
    type Buffer = u64;
}

impl Sealed for u32 {
    type Buffer = u8;
}

struct H<T: Sealed> {
    a: u8,
    b: T::Buffer,
    c: u16,
}

struct W<T: Sealed> {
    h: H<T>,
    n: usize,
}

fn take<T: Sealed>(x: T::Buffer) -> T::Buffer {
    x
}

fn main() {
    let w = W::<u8> { h: H { a: 1, b: 7u64, c: 2 }, n: 3 };
    let v = W::<u32> { h: H { a: 4, b: 5u8, c: 6 }, n: 7 };
    let t = take::<u8>(9u64);
    println!("{} {} {} {} {} {} {}", w.h.a, w.h.b, w.h.c, w.n, v.h.a, v.h.b, t);
}
