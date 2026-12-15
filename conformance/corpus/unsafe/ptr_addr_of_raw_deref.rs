// kind = "pass"
// stdout = "20 41\n"
// exit = 0
// ---
// The shape anyhow writes: the field's address is taken through a raw pointer's
// dereference, which names the place without reading it.
use core::ptr;

struct Inner {
    a: u32,
    b: u32,
}

fn main() {
    let inner = Inner { a: 10, b: 20 };
    let raw: *const Inner = &inner;
    let b = unsafe { ptr::addr_of!((*raw).b) };
    let a = unsafe { ptr::addr_of!((*raw).a) };
    let first = unsafe { *a };
    let second = unsafe { *b };
    println!("{} {}", second, first + second + 11);
}
