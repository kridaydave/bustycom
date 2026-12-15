// The `&mut` half of the rule, one slice long: a `&mut [u8]` handed out through a
// `&self` receiver is a write through a shared reference, which rustc refuses as E0596
// where the body takes the borrow. This build checks no lifetimes and refuses the
// signature instead, the same stance `mutable_ref_from_shared.rs` takes for `&mut T`: a
// `&mut [u8]` return is accepted only from a `&mut` parameter or a `&mut` receiver.
struct Store {
    bytes: [u8; 2],
}

impl Store {
    fn as_bytes_mut(&self) -> &mut [u8] {
        // A diverging body, because the claim this row makes is about the
        // signature: rustc accepts `&self -> &mut [u8]` when the body never hands
        // the borrow back, and a body that writes through `&self` is rustc's own
        // E0596 rather than a surface this build is owed.
        loop {}
    }
}

fn main() {
    let store = Store { bytes: [1, 2] };
    println!("{:?}", store.as_bytes_mut());
}
