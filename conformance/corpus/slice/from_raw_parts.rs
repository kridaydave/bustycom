// kind = "pass"
// stdout = "[10, 11, 12, 13]\n[12, 13]\n4\n0\n406\nabcde\n[0, 0, 0, 9]\n[5]\n[]\n"
// exit = 0
//
// `slice::from_raw_parts(ptr, len)` is the address the pointer holds beside the
// length, and every position a bare address can come from is here: an array's
// `as_ptr`, a pointer walked on by `.add`, a `&[T]` parameter (so the pointer
// arrives in a slot rather than in the buffer's own alloca), a `MaybeUninit<u8>`
// array cast to `*const u8` — `anyhow`'s `Buf::as_str` is exactly that — a `u16`
// buffer whose elements are two bytes wide, a zero length, and a `*mut` view
// written through after the slice was built. The last line is the provenance
// question: if the pair were built from the address of the slot holding the
// pointer instead of the pointer itself, `view` would print the stack word's
// bytes. It prints the buffer's. The last two lines are the other two shapes an
// address arrives in: a `&T` the call coerces to `*const T`, and an integer cast
// to a pointer with a zero length, which is the one address nothing may read.
// ---
use std::mem::MaybeUninit;

fn tail(xs: &[u8], n: usize) -> &[u8] {
    unsafe { std::slice::from_raw_parts(xs.as_ptr().add(2), n) }
}

fn sum(ws: &[u16]) -> u32 {
    let s: &[u16] = unsafe { core::slice::from_raw_parts(ws.as_ptr(), ws.len()) };
    let mut total = 0u32;
    let mut i = 0usize;
    while i < s.len() {
        total += s[i] as u32;
        i += 1;
    }
    total
}

struct Buf {
    bytes: [MaybeUninit<u8>; 8],
    written: usize,
}

impl Buf {
    fn as_str(&self) -> &str {
        unsafe {
            std::str::from_utf8_unchecked(std::slice::from_raw_parts(
                self.bytes.as_ptr().cast::<u8>(),
                self.written,
            ))
        }
    }
}

fn main() {
    let xs = [10u8, 11, 12, 13];
    let whole: &[u8] = unsafe { std::slice::from_raw_parts(xs.as_ptr(), 4) };
    println!("{:?}", whole);
    println!("{:?}", tail(&xs, 2));
    println!("{}", whole.len());
    let empty: &[u8] = unsafe { std::slice::from_raw_parts(xs.as_ptr(), 0) };
    println!("{}", empty.len());

    let ws = [1u16, 2, 3, 400];
    println!("{}", sum(&ws));

    let b = Buf { bytes: [MaybeUninit::uninit(); 8], written: 5 };
    let fill = b.bytes.as_ptr().cast::<u8>() as *mut u8;
    let mut i = 0usize;
    while i < 5 {
        unsafe {
            *fill.add(i) = b'a' + i as u8;
        }
        i += 1;
    }
    println!("{}", b.as_str());

    let mut owned = [0u8; 4];
    let p = owned.as_mut_ptr();
    let view: &[u8] = unsafe { std::slice::from_raw_parts(p, 4) };
    unsafe {
        *p.add(3) = 9;
    }
    println!("{:?}", view);

    let one = 5u8;
    let borrowed: &[u8] = unsafe { std::slice::from_raw_parts(&one, 1) };
    println!("{:?}", borrowed);
    let none: &[u8] = unsafe { std::slice::from_raw_parts(1 as *const u8, 0) };
    println!("{:?}", none);
}
