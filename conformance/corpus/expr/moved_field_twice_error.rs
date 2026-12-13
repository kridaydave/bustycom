// kind = "error"
// code = "E0382"
//
// The same field moved twice: the first move leaves the slot empty, and rustc's
// E0382 says so at the second read instead of taking a second owner of one buffer.
// ---
struct S {
    bytes: Vec<u8>,
}

impl S {
    fn take(self) -> Vec<u8> {
        let a = self.bytes;
        let b = self.bytes;
        a
    }
}

fn main() {
    let s = S { bytes: vec![1u8; 2] };
    println!("{}", s.take().len());
}
