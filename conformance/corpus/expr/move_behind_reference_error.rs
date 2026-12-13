// kind = "error"
// code = "E0507"
//
// A field moved out of a place a reference reaches: `&mut self` gave the caller a
// value to write through, and a move would leave nothing there. rustc's E0507.
// ---
struct B {
    bytes: Vec<u8>,
}

impl B {
    fn take(&mut self) -> Vec<u8> {
        self.bytes
    }
}

fn main() {
    let mut b = B { bytes: vec![1u8; 3] };
    let v = b.take();
    println!("{}", v.len());
}
