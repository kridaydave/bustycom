// kind = "pass"
// stdout = "2 2 0\n2 2 1\n0\n7\n"
// exit = 0
//
// A zero-sized field takes a slot in the layout and gives nothing back: the
// struct keeps the alignment of its real field whether the marker is declared
// first or last, a struct of two markers is 0 bytes with alignment 1, and
// `PhantomData<u8>` itself is 0 bytes. The last line is the value round trip a
// layout is only worth anything if it survives.
// ---
use core::marker::PhantomData;

struct Head {
    m: PhantomData<u8>,
    a: u16,
}

struct Tail {
    a: u16,
    m: PhantomData<u8>,
}

struct Only {
    m: PhantomData<u8>,
    n: PhantomData<&'static [u8]>,
}

fn main() {
    println!("{} {} {}", core::mem::size_of::<Head>(), core::mem::size_of::<Tail>(), core::mem::size_of::<Only>());
    println!("{} {} {}", core::mem::align_of::<Head>(), core::mem::align_of::<Tail>(), core::mem::align_of::<Only>());
    println!("{}", core::mem::size_of::<PhantomData<u8>>());
    let h = Head { m: PhantomData, a: 7 };
    println!("{}", h.a);
}
