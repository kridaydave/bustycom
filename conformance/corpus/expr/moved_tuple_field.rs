// kind = "pass"
// stdout = "4 1\n"
// exit = 0
//
// A tuple field is the same partial move as a named one: the read takes the first
// vector out of `self.pair`, and the second is still released by the parent.
// ---
struct T {
    pair: (Vec<u8>, Vec<u8>),
}

impl T {
    fn take(self) -> Vec<u8> {
        self.pair.0
    }
}

fn main() {
    let t = T { pair: (vec![1u8; 4], vec![2u8; 4]) };
    let v = t.take();
    println!("{} {}", v.len(), v[0]);
}
