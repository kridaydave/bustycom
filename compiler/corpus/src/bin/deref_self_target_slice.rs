// `impl Deref` with `type Target = [u8]` and `fn deref(&self) -> &Self::Target`:
// memchr's `CowBytes` signature. A reference to a slice is the slice — the fat
// pointer — so the projection's `&` and the body's `&[u8]` are one type. Written
// as a reference to an unsized pointee the body was refused `expected &&[u8]`.

use core::ops::Deref;

struct Bytes {
    inner: [u8; 3],
    used: usize,
}

impl Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        &self.inner[..self.used]
    }
}

fn main() {
    let bytes = Bytes { inner: [7, 8, 9], used: 2 };
    let view: &[u8] = bytes.deref();
    println!("{} {}", view.len(), view[1]);
}
