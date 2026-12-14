// A shipped ops trait named through a module import: `use core::ops;` then
// `impl ops::Deref`, and the same trait through a renaming import. memchr writes
// the first shape, and only the written-out path (`core::ops::Deref`) resolved.

use core::ops;
use core::ops::Deref;
use std::ops as arithmetic;

struct Bytes(Vec<u8>);

impl ops::Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

struct Wide(Vec<u16>);

impl arithmetic::Deref for Wide {
    type Target = [u16];

    fn deref(&self) -> &[u16] {
        &self.0
    }
}

struct Count(u32);

impl ops::Add for Count {
    type Output = Count;

    fn add(self, other: Count) -> Count {
        Count(self.0 + other.0)
    }
}

fn main() {
    let bytes = Bytes(vec![7, 8, 9]);
    let wide = Wide(vec![4, 5]);
    println!("{} {}", bytes.deref().len(), wide.deref().len());
    println!("{}", (Count(2) + Count(3)).0);
}
