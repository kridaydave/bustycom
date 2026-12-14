// kind = "pass"
// stdout = "3 false 0 true\n"
// exit = 0
//
// A user `Deref` whose `Target` is a slice: `b.len()` and `b.is_empty()` are the
// fat pointer's second word, and rustc's method probe walks the `Deref` level to
// reach them. The method lookup walked a `str` target and stopped at any other
// unsized one, so the same call on a `[u8]` target was an E0599 for a method
// rustc finds — memchr's `Prefilter::is_empty` is written this way.
// ---
struct Bytes {
    inner: Vec<u8>,
}

impl std::ops::Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.inner
    }
}

fn main() {
    let bytes = Bytes { inner: vec![7, 8, 9] };
    let empty = Bytes { inner: Vec::new() };
    println!("{} {} {} {}", bytes.len(), bytes.is_empty(), empty.len(), empty.is_empty());
}
