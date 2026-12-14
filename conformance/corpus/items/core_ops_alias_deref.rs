// kind = "pass"
// stdout = "4\n9\n12\n"
// exit = 0
//
// `memchr` 2.8.4 writes `use core::ops;` and then `impl<'a> ops::Deref for
// CowBytes<'a>` whose `Target` is `[u8]` (`src/cow.rs:27`). The qualifier is the
// imported module alias, not the shipped `core::ops` path, so the impl names the
// same trait `impl core::ops::Deref` does and the compiler reads it through the
// module the alias resolves to — the module, not the spelling, decides.
//
// The deref is called explicitly (`c.deref()`), which is the method the row
// declares and the one a `no_std` caller reaches. A caller's `c.len()` or `&*c`
// over an *unsized* target is a separate shape this build still refuses by name
// (`a borrow of a place reached through a user Deref whose target is unsized`),
// so the case does not lean on it.
//
// `DerefMut` is the same row's other half: the write through `*cell` must land in
// the wrapper's own field, which the third line proves.
// ---
use std::ops::{self, Deref};

pub struct CowBytes<'a>(&'a [u8]);

impl<'a> ops::Deref for CowBytes<'a> {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.0
    }
}

pub struct Cell2(i64);

impl ops::Deref for Cell2 {
    type Target = i64;

    fn deref(&self) -> &i64 {
        &self.0
    }
}

impl ops::DerefMut for Cell2 {
    fn deref_mut(&mut self) -> &mut i64 {
        &mut self.0
    }
}

fn main() {
    let data = [7u8, 8, 9, 10];
    let c = CowBytes(&data);
    let bytes: &[u8] = c.deref();
    println!("{}", bytes.len());
    println!("{}", bytes[2]);
    let mut cell = Cell2(5i64);
    *cell = 12i64;
    println!("{}", *cell);
}
