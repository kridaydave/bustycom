// kind = "pass"
// stdout = "3 17\n"
// exit = 0
//
// `impl Deref` whose `deref` answers `&Self::Target` where the impl binds
// `Target` to the slice `[u8]`:
// a reference to a slice is the slice (the fat pointer), the same rule `&str` and
// `*const [T]` already follow, so the signature's `&Self::Target` is the `&[u8]`
// the body answers. Left as a reference to an unsized pointee the declaration
// compared `&&[u8]` against `&[u8]` and refused the body — memchr's `CowBytes`
// writes exactly this signature.
// ---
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
    let bytes = Bytes { inner: [7, 8, 9], used: 3 };
    let view: &[u8] = bytes.deref();
    println!("{} {}", view.len(), view[1] + view[2]);
}
