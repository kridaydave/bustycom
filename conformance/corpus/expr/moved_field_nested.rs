// kind = "pass"
// stdout = "4 1\n"
// exit = 0
//
// A field moved out of a field: the cut leaves `inner.bytes` naming nothing, and
// both `inner.rest` and `tail` are still the parent's — each released once.
// ---
struct Inner {
    bytes: Vec<u8>,
    rest: Vec<u8>,
}

struct Outer {
    inner: Inner,
    tail: Vec<u8>,
}

impl Outer {
    fn take(self) -> Vec<u8> {
        self.inner.bytes
    }
}

fn main() {
    let o = Outer {
        inner: Inner { bytes: vec![1u8; 4], rest: vec![2u8; 4] },
        tail: vec![3u8; 4],
    };
    let v = o.take();
    println!("{} {}", v.len(), v[0]);
}
