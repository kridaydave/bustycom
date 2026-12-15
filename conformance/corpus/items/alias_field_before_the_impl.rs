// kind = "pass"
// stdout = "2 10\n"
// exit = 0
//
// A struct whose field names a generic type alias applied to the struct's own
// parameter, with an `impl<T>` under it that names the instantiation —
// `proc-macro2`'s `struct RcVecIntoIter<T> { inner: vec::IntoIter<T> }` and the
// `impl<T> Iterator for RcVecIntoIter<T>` beneath it (`src/rcvec.rs:20`). The
// field pass runs before the alias pass, so this field waits for the alias's row;
// the impl instantiates the struct before that wait is over, and the build answered
// `an instantiation of Boxes, a type declared without a layout this build can
// build` for a program rustc compiles.
// ---
extern crate alloc;

use alloc::vec::Vec;

type Words<T> = Vec<T>;

struct Boxes<T> {
    words: Words<T>,
}

impl<T> Boxes<T> {
    fn count(&self) -> usize {
        self.words.len()
    }

    fn at(&self, index: usize) -> &T {
        let slice: &[T] = &self.words[..];
        &slice[index]
    }
}

fn main() {
    let mut words: Vec<u64> = Vec::new();
    words.push(7);
    words.push(9);
    let boxes = Boxes { words };
    println!("{} {}", boxes.count(), *boxes.at(1) + 1);
}
