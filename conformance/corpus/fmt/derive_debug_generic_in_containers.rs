// kind = "pass"
// stdout = "Outer { items: [Inner { v: 1 }, Inner { v: 2 }], maybe: Some(Inner { v: 3 }), pair: [Inner { v: 4 }, Inner { v: 5 }] }\n"
// exit = 0
//
// The same delegation one container down: a vector, an `Option` and an array
// whose elements are a generic instantiation. The container walks are the ones
// this build already writes, and each element is printed through the element
// type's own `Debug` — so the widening reaches inside a container without a new
// walk.
// ---
#[derive(Debug)]
struct Inner<T> {
    v: T,
}

#[derive(Debug)]
struct Outer {
    items: Vec<Inner<u8>>,
    maybe: Option<Inner<u16>>,
    pair: [Inner<u32>; 2],
}

fn main() {
    let o = Outer {
        items: vec![Inner { v: 1u8 }, Inner { v: 2u8 }],
        maybe: Some(Inner { v: 3u16 }),
        pair: [Inner { v: 4u32 }, Inner { v: 5u32 }],
    };
    println!("{:?}", o);
}
