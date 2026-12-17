// kind = "refuse"
// stdout = "16\n"
// exit = 0
// code = "BUSTY002"
//
// `size_of_val` of a trait object. rustc reads the width out of the vtable's own
// first word; this build's vtable is a dropper beside the trait's methods and
// carries no size, so the call is refused by the name of the object rather than
// answered with the sixteen bytes the reference itself occupies — a number rustc
// gives for no payload.
//
// The row exists because this program used to raise `BUSTY001`, the code an
// internal invariant reports: a build-green, gate-green tree shipped it while
// every lane read clean. A refusal is a result here and an internal error is not,
// so a regression to one fails this row.
// ---
use core::mem::size_of_val;

trait Speak {
    fn speak(&self) -> i32;
}

struct Dog {
    loud: u8,
    word: u64,
}

impl Speak for Dog {
    fn speak(&self) -> i32 {
        self.word as i32
    }
}

fn main() {
    let dog = Dog { loud: 1, word: 7 };
    let object: &dyn Speak = &dog;
    println!("{}", size_of_val(object));
}
