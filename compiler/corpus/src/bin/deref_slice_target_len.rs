// `impl Deref` with `type Target = [T]`: the other unsized target a `Deref` may
// bind. `len` and `is_empty` are the fat pointer's second word, so a method call
// on the wrapper reaches them through the `Deref` level rustc's probe walks —
// the same level `p48_deref_str_target` reaches for `str`.

use core::ops::Deref;

struct Bytes {
    inner: [u8; 3],
    used: usize,
}

impl Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.inner[..self.used]
    }
}

struct All;

impl Deref for All {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &[1, 2]
    }
}

fn main() {
    let bytes = Bytes { inner: [7, 8, 9], used: 2 };
    println!("{} {}", bytes.len(), bytes.is_empty());
    let all = All;
    println!("{} {}", all.len(), all.is_empty());
    let view = bytes.deref();
    println!("{} {}", view.len(), view[1]);
}
