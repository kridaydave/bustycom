// kind = "pass"
// stdout = "67\n66\n65\n4\n"
// exit = 0
//
// `std::io::Bytes`, the adapter `Read::bytes` hands back: one byte per turn, with
// `Ok(0)` from `read` being the end. `serde_json`'s `IoRead` holds one behind its
// own `LineColIterator` (`serde_json/src/read.rs:153`), and the wall was the import
// at `src/io/mod.rs:20` — `std::io` ships as a module and `Bytes` was not in it.
//
// The type and its walk are rustc's. The constructor is not written in the prelude
// because rustc's `Read::bytes` is a *provided* method — a trait method with a body
// — and this build writes no trait method body; the checker builds `Bytes { inner }`
// at a `.bytes()` call the way it builds `Rev { iter }` at a `.rev()` (`bytes_call`
// in `busty-typeck`), so a user `impl Read` is the only door and the field stays
// private. Both receiver shapes are here because a crate reaches this adapter
// through a type parameter (`drain<R: Read>`) and through a concrete reader.
//
// The error arm of `next` is not exercised: a read that fails needs an
// `io::Error` a program can construct, and `Error::new` is not built.
// ---
use std::io::Bytes;
use std::io::Read;

struct Counter {
    n: u8,
}

impl Read for Counter {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.n == 0 {
            return Ok(0);
        }
        buf[0] = 64 + self.n;
        self.n = self.n - 1;
        Ok(1)
    }
}

fn drain<R: Read>(reader: R) -> usize {
    let mut it = reader.bytes();
    let mut count = 0;
    while let Some(v) = it.next() {
        match v {
            Ok(_b) => count = count + 1,
            Err(_) => count = count + 100,
        }
    }
    count
}

fn main() {
    let reader = Counter { n: 3 };
    let mut it: Bytes<Counter> = reader.bytes();
    while let Some(v) = it.next() {
        match v {
            Ok(b) => println!("{}", b),
            Err(_) => println!("err"),
        }
    }
    println!("{}", drain(Counter { n: 4 }));
}
