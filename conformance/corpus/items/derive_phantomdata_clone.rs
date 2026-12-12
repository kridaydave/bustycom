// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `#[derive(Clone)]` on a struct whose marker field has to be `Clone` itself:
// `memchr`'s `Iter` derives both `Clone` and `Debug`, and the marker's prelude
// impls are what make the derived body compile.
// ---
use core::marker::PhantomData;

#[derive(Clone)]
struct Holder {
    a: u8,
    m: PhantomData<&'static [u8]>,
}

fn main() {
    let h = Holder { a: 7, m: PhantomData };
    let h2 = h.clone();
    println!("{}", h2.a);
}
