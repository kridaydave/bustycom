// The value-slot half of the resolution classification: a type alias has no
// value under its own name, and the answer is a diagnostic rather than a body
// the checker drops. rustc's E0423, same words.
mod m {
    pub type P = u8;
}

use m::P;

fn main() {
    let x = P;
    println!("{}", x);
}
