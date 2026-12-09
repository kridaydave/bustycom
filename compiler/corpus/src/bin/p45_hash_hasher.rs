//! `std::hash::Hasher` as a trait, and `Hash::hash` generic over it: a crate writes
//! its own `impl Hash` with `fn hash<H: Hasher>`, a generic function passes the sink
//! through, and the default hasher is built by the path rustc puts it at.
//!
//! No hash *value* is printed, in this program or in either compiler: the sink is
//! FNV-1a here and SipHash-1-3 with a per-process seed there. What is printed is
//! the promise the derive and the trait both make — equal values hash equal, a
//! changed field changes the hash — which is the same answer under `rustc`.

use std::collections::hash_map::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;

struct Version {
    major: u64,
    minor: u64,
}

impl Hash for Version {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.major);
        state.write_u64(self.minor);
    }
}

fn mix<H: Hasher>(value: &Version, state: &mut H) {
    value.hash(state);
}

fn digest(value: &Version) -> u64 {
    let mut sink = DefaultHasher::new();
    mix(value, &mut sink);
    sink.finish()
}

#[derive(Hash)]
struct Derived {
    name: u64,
    ready: bool,
}

fn main() {
    let a = Version { major: 1, minor: 2 };
    let b = Version { major: 1, minor: 2 };
    let c = Version { major: 1, minor: 3 };
    println!("{}", digest(&a) == digest(&b));
    println!("{}", digest(&a) == digest(&c));

    let one = Derived { name: 7, ready: true };
    let also = Derived { name: 7, ready: true };
    let other = Derived { name: 7, ready: false };
    let mut sink = DefaultHasher::new();
    one.hash(&mut sink);
    let first = sink.finish();
    let mut sink = DefaultHasher::new();
    also.hash(&mut sink);
    println!("{}", first == sink.finish());
    let mut sink = DefaultHasher::new();
    other.hash(&mut sink);
    println!("{}", first != sink.finish());
}
