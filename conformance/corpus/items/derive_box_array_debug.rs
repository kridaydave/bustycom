// kind = "pass"
// stdout = "Finder { masks: [Inner { x: 1 }, Inner { x: 2 }], n: 2 }\nBuf { data: [0, 0, 0], len: 0 }\n"
// exit = 0
//
// `Debug` over a `Box` of an array walks through the box to the array's
// elements — memchr's `Finder { masks: Box<[Mask; 256]> }`, whose derive the
// one-container walk refused by name. Beside it, `Default` on a const-length
// array field and `Debug`'s walk of an array whose length is not a literal:
// both spell the length as the type did and read no number.
// ---
#[derive(Debug)]
struct Inner {
    x: u64,
}

#[derive(Debug)]
struct Finder {
    masks: Box<[Inner; 2]>,
    n: usize,
}

const CAP: usize = 3;

#[derive(Default, Debug)]
struct Buf {
    data: [u8; CAP],
    len: usize,
}

fn main() {
    println!("{:?}", Finder { masks: Box::new([Inner { x: 1 }, Inner { x: 2 }]), n: 2 });
    println!("{:?}", Buf::default());
}
