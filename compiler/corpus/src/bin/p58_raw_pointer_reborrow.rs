// `&*p` where `p` is a thin raw pointer: the pointer is a *value*, not a place,
// and the reference is that value read as a reference to its pointee. Naming it a
// borrow of a temporary refused zmij's `digits2`, which is
// `&*DIGITS2.0.as_ptr().cast::<u16>().add(value)` — a `'static` reference into a
// `static` table, exactly as this program hands one out, reads it back after the
// call that made it has returned, and prints the pair the table holds there.
static DIGITS: [u8; 6] = *b"123456";

unsafe fn pair(index: usize) -> &'static u16 {
    unsafe { &*DIGITS.as_ptr().cast::<u16>().add(index) }
}

fn main() {
    let first = unsafe { pair(0) };
    let second = unsafe { pair(1) };
    println!("{} {} {}", *first, *second, *first + *second);
}
