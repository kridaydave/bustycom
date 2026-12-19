// kind = "error"
// code = "E0507"
//
// The move the wall was about, and it must still be refused: a `Box` field taken
// out of a place a reference reaches empties the box's slot under a borrower's
// promise that the storage stays put. rustc's `E0507`.
//
// The wall beside it (`mut_method_on_box_field`) was the same sentence printed
// for a *call* that moves nothing — so a fix that only silenced the reading had
// to be able to tell this program from that one.
// ---
struct Payload {
    bytes: Vec<u8>,
}

struct Holder(Box<Payload>);

fn take(h: &Holder) -> Box<Payload> {
    h.0
}

fn main() {
    let h = Holder(Box::new(Payload { bytes: vec![1u8, 2] }));
    let p = take(&h);
    println!("{}", p.bytes.len());
}
