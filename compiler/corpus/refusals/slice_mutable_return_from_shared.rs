// The `&mut` half of the rule, one slice long: a `&mut [u8]` handed out through a
// `&self` receiver is a write through a shared reference, which rustc refuses as E0596
// where the body takes the borrow. This build refuses it at the same place and with the
// same code, so the table pins rustc's rather than the build's own sentence: a `&mut`
// return is accepted only from a `&mut` parameter or a `&mut` receiver.
struct Store {
    bytes: [u8; 2],
}

impl Store {
    fn as_bytes_mut(&self) -> &mut [u8] {
        &mut self.bytes
    }
}

fn main() {
    let store = Store { bytes: [1, 2] };
    println!("{:?}", store.as_bytes_mut());
}
