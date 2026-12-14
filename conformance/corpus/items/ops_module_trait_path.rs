// kind = "pass"
// stdout = "3 2\n5\n"
// exit = 0
//
// A shipped ops trait named through a module import rather than written out:
// `use core::ops;` then `impl ops::Deref for W`, and the same through a renaming
// import (`use std::ops as arithmetic;`). The qualifier is followed through the
// module graph, so all three spellings of one trait reach the one row — memchr
// writes `use core::ops;` and `impl ops::Deref for CowBytes`, and the imported
// spelling used to be refused as a missing surface while the written-out one
// resolved. A module the crate declares itself is still its own trait, not this one.
// ---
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
