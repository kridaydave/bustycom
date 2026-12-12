// kind = "pass"
// stdout = "Outer { i: Inner { v: 4 } }\n"
// exit = 0
//
// A `#[derive(Debug)]` field whose type is a user generic at a concrete
// instantiation: the field prints through its own `Debug`, the same delegation a
// named field already got, and the instantiation's argument is printed by the
// impl that type's own derive wrote. memchr's `avx2::One` is this shape with
// `generic::One<__m128i>` for the field, and this is the smallest program that
// refused before the leaf existed.
// ---
#[derive(Debug)]
struct Inner<T> {
    v: T,
}

#[derive(Debug)]
struct Outer {
    i: Inner<u8>,
}

fn main() {
    let o = Outer { i: Inner { v: 4u8 } };
    println!("{:?}", o);
}
