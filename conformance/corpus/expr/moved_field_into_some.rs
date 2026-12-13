// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// A moved field carried into `Some(...)`: the value goes into the option's payload
// and the struct that held it is left with nothing to release there.
// ---
struct B {
    bytes: Vec<u8>,
}

struct S {
    inner: B,
    tail: Vec<u8>,
}

impl S {
    fn take(self) -> Option<B> {
        Some(self.inner)
    }
}

fn main() {
    let s = S { inner: B { bytes: vec![9u8; 4] }, tail: vec![1u8; 2] };
    match s.take() {
        Some(b) => println!("{}", b.bytes.len()),
        None => println!("none"),
    }
}
