// kind = "error"
// code = "E0509"
//
// A type that implements `Drop` cannot give a field away: the destructor runs on a
// value with a hole in it. rustc refuses with E0509, and this build must too — the
// alternative is a drop that releases a buffer somebody else now owns.
// ---
struct S {
    bytes: Vec<u8>,
}

impl Drop for S {
    fn drop(&mut self) {
        println!("drop {}", self.bytes.len());
    }
}

impl S {
    fn take(self) -> Vec<u8> {
        self.bytes
    }
}

fn main() {
    let s = S { bytes: vec![4u8; 4] };
    let v = s.take();
    println!("{}", v.len());
}
