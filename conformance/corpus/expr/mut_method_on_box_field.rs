// kind = "pass"
// stdout = "7\n24\n[2]\n"
// exit = 0
//
// A `&mut self` method on a field behind a `Box`, called from a `&mut self`
// method of the type that owns it. The receiver autoderefs the box and borrows
// the pointee; it never moves the field out, so `self.0.add(v)` is an ordinary
// call.
//
// The build refused this as `cannot move out of `self.0` which is behind a
// reference` — `csv 1.4.0`'s wall at `src/byte_record.rs:400` on
// `self.0.bounds.add(e)` — because the tables that answer a method *name* before
// the lookup runs asked for the receiver's type by reading it as a value, and a
// value read of a field behind a reference is a move. `add` is one of those
// names (the raw-pointer arithmetic), which is why the crate's `Bounds::add` met
// a wall no other method name met: `bump` on the same field and the same box
// compiled all along.
//
// So the rows below come in pairs — the same call under a name the build
// answers from a table (`add`, `read`, `is_null`, `as_ptr`) and its neighbour
// under a name only the lookup knows — and the last two rows are the reads that
// must not change: a `u64` field taken by value out of the box, and a borrow of
// a field that owns storage.
// ---
struct Counter {
    n: u64,
    log: Vec<u64>,
}

impl Counter {
    fn add(&mut self, v: u64) {
        self.n += v;
        self.log.push(v);
    }
    fn bump(&mut self, v: u64) {
        self.n += v;
    }
    fn read(&mut self) -> u64 {
        self.n
    }
    fn is_null(&mut self) -> u64 {
        self.n + 1
    }
    fn as_ptr(&mut self) -> u64 {
        self.n + 2
    }
}

struct Holder(Box<Counter>);

impl Holder {
    fn add(&mut self, v: u64) {
        self.0.add(v);
    }
    fn bump(&mut self, v: u64) {
        self.0.bump(v);
    }
    fn named(&mut self) -> u64 {
        self.0.read() + self.0.is_null() + self.0.as_ptr()
    }
    fn total(&self) -> u64 {
        self.0.n
    }
    fn log(&self) -> &[u64] {
        &self.0.log
    }
}

fn main() {
    let mut h = Holder(Box::new(Counter { n: 1, log: Vec::new() }));
    h.add(2);
    h.bump(4);
    println!("{}", h.total());
    println!("{}", h.named());
    println!("{:?}", h.log());
}
