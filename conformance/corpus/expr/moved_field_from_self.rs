// kind = "pass"
// stdout = "4 7\n"
// exit = 0
//
// `self.bytes` in a method that consumes `self` is a partial move: the field goes
// to the return place, and `self`'s own drop must not free the buffer it no longer
// holds. Before the field was cut out of the place, the copy and the parent's glue
// both released it — `free(): double free detected`.
// ---
struct B {
    bytes: Vec<u8>,
}

impl B {
    fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

fn main() {
    let b = B { bytes: vec![7u8; 4] };
    let v = b.into_bytes();
    println!("{} {}", v.len(), v[0]);
}
