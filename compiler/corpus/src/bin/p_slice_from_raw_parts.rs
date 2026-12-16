// `slice::from_raw_parts(ptr, len)`: ryu's `Buffer::format_finite` and anyhow's
// `Buf::as_str` build a slice from a buffer address and a length, and this build
// answers the two words the pointer and the length already are. The address is
// taken four ways — an array's `as_ptr`, a pointer walked on by `.add`, a `&[T]`
// parameter, and a `MaybeUninit<u8>` array cast to `*const u8` — and the slice is
// read back by index, by `len` and as text through `from_utf8_unchecked`.
use std::mem::MaybeUninit;

fn window(xs: &[u8], n: usize) -> &[u8] {
    unsafe { std::slice::from_raw_parts(xs.as_ptr().add(1), n) }
}

fn main() {
    let bytes = [7u8, 8, 9, 10];
    let all: &[u8] = unsafe { std::slice::from_raw_parts(bytes.as_ptr(), 4) };
    println!("{:?}", all);
    println!("{:?}", window(&bytes, 2));
    println!("{} {}", all.len(), all[2]);

    let words = [1u16, 2, 3, 400];
    let seen: &[u16] = unsafe { std::slice::from_raw_parts(words.as_ptr(), words.len()) };
    println!("{}", seen[3] as u32);

    let empty: &[u8] = unsafe { std::slice::from_raw_parts(bytes.as_ptr(), 0) };
    println!("{}", empty.len());

    let buf = Buf { bytes: [MaybeUninit::uninit(); 8], written: 5 };
    let fill = buf.bytes.as_ptr().cast::<u8>() as *mut u8;
    let mut i = 0usize;
    while i < 5 {
        unsafe {
            *fill.add(i) = b'a' + i as u8;
        }
        i += 1;
    }
    println!("{}", buf.as_str());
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
