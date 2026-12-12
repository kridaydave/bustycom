// kind = "pass"
// stdout = "Sys { data: PhantomData<&[u8]>, mut_ref: PhantomData<&mut u8>, unit: PhantomData<()>, ptr: PhantomData<*const u8>, func: PhantomData<fn(u8) -> u64>, pair: PhantomData<(u8, u16)>, arr: PhantomData<[u8; 4]>, ch: PhantomData<char>, n: 3 }\n"
// exit = 0
//
// `PhantomData<T>`'s `Debug` is `PhantomData<` + `type_name::<T>()` + `>`: the
// name comes from the type, not from the value, and rustc 1.99 elides a lifetime
// (`&[u8]`, not `&'static [u8]`). `memchr` refuses on exactly this shape — a
// `#[derive(Debug)]` on `Iter` with a `PhantomData<&[u8]>` field — so the nine
// shapes here are the ones the leaf has to spell from the source alone: a
// reference, a mutable reference, the unit, a raw pointer, a function pointer, a
// tuple, an array of literal length, a `char`, and a real field after them.
// ---
use core::marker::PhantomData;

#[derive(Debug)]
struct Sys {
    data: PhantomData<&'static [u8]>,
    mut_ref: PhantomData<&'static mut u8>,
    unit: PhantomData<()>,
    ptr: PhantomData<*const u8>,
    func: PhantomData<fn(u8) -> u64>,
    pair: PhantomData<(u8, u16)>,
    arr: PhantomData<[u8; 4]>,
    ch: PhantomData<char>,
    n: usize,
}

fn main() {
    let s = Sys {
        data: PhantomData,
        mut_ref: PhantomData,
        unit: PhantomData,
        ptr: PhantomData,
        func: PhantomData,
        pair: PhantomData,
        arr: PhantomData,
        ch: PhantomData,
        n: 3,
    };
    println!("{:?}", s);
}
