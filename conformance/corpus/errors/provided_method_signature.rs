// kind = "error"
// code = "E0053"
//
// An override of a method rustc provides from the trait's own body, given a
// return type that is not the provided one: `Iterator::size_hint` answers
// `(usize, Option<usize>)`, so `-> u8` is rustc's E0053. The trait's declaration
// here names only the required member (`next`), which is why the provided shape
// has to come from rustc's own signature rather than from the splice.
// ---
struct Countdown {
    left: u8,
}

impl Iterator for Countdown {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        None
    }

    fn size_hint(&self) -> u8 {
        self.left
    }
}

fn main() {
    let mut walk = Countdown { left: 2 };
    let _ = walk.next();
    println!("{}", 2);
}
