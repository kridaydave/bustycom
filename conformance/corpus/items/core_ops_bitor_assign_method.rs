// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// The compound-assignment shape: `BitOrAssign` takes `&mut self` and returns
// nothing, so its row carries a mutable-reference receiver and declares no
// `Output` at all — an impl that wrote one would be rustc's E0437 here as
// anywhere else. `anstyle`'s `Effects` and `Style` implement this trait and the
// ten beside it exactly this way.
// ---
use core::ops::BitOrAssign;

struct E(u16);

impl BitOrAssign for E {
    fn bitor_assign(&mut self, rhs: E) {
        self.0 |= rhs.0;
    }
}

fn main() {
    let mut a = E(1);
    let b = E(4);
    a.bitor_assign(b);
    println!("{}", a.0);
}
