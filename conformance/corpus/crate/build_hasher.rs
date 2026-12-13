// kind = "pass"
// stdout = "304891\n"
// exit = 0
//
// `std::hash::BuildHasher`: the trait a table is generic over when the caller
// supplies the hash. A crate implements it for its own seed type, names the hasher
// it builds through the associated type, and a generic function takes the builder
// by bound and hashes through what it builds — the whole surface rustc's has, minus
// `hash_one`, which rustc provides from `build_hasher` with a body and this build
// refuses trait methods with bodies.
//
// The `Hasher` impl below writes `write`, `finish` and the narrower writers and
// nothing else, because rustc's `Hasher` declares exactly that set: an extra member
// here used to make every user-written hasher fail under rustc with `E0407`, so the
// two lists are now the same and this file compiles under both.
// ---
use std::hash::{BuildHasher, Hasher};

struct Folding {
    total: u64,
}

impl Hasher for Folding {
    fn write(&mut self, bytes: &[u8]) {
        let mut i = 0usize;
        while i < bytes.len() {
            self.total = self.total * 31 + bytes[i] as u64;
            i = i + 1;
        }
    }

    fn finish(&self) -> u64 {
        self.total
    }

    fn write_u8(&mut self, value: u8) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_u16(&mut self, value: u16) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_u32(&mut self, value: u32) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_u64(&mut self, value: u64) {
        self.total = self.total * 31 + value;
    }

    fn write_usize(&mut self, value: usize) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_i8(&mut self, value: i8) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_i16(&mut self, value: i16) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_i32(&mut self, value: i32) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_i64(&mut self, value: i64) {
        self.total = self.total * 31 + value as u64;
    }

    fn write_isize(&mut self, value: isize) {
        self.total = self.total * 31 + value as u64;
    }
}

struct Seed {
    start: u64,
}

impl BuildHasher for Seed {
    type Hasher = Folding;

    fn build_hasher(&self) -> Folding {
        Folding { total: self.start }
    }
}

fn digest<B: BuildHasher>(seed: &B, text: &[u8]) -> u64 {
    let mut hasher = seed.build_hasher();
    hasher.write(text);
    hasher.finish()
}

fn main() {
    let seed = Seed { start: 7 };
    println!("{}", digest(&seed, b"abc"));
}
