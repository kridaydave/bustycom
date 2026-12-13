// kind = "error"
// code = "E0507"
//
// A `&mut self` method borrows the value it writes through, so reading `self.bytes`
// by value would move it out of a place that keeps nothing: rustc's E0507.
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
    let mut b = B { bytes: vec![1u8; 4] };
    let v = b.take();
    println!("{}", v.len());
}
