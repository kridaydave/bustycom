// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// The control for `impl_method_in_a_block_sees_the_blocks_use.rs`: the same method
// bodies with the `use` at the module's top level and the `impl` written there too.
// This program compiled before the block-scope fix and still does, so what the
// companion case proves is the block, not the shape of an `impl`'s signature — a
// module's `use` reaches every item the module declares, methods included.
// ---
mod lib {
    pub mod mynet {
        pub struct Addrish(pub u8);
    }
    pub fn bump(n: u8) -> u8 {
        n + 1
    }
}

use crate::lib::bump;
use crate::lib::mynet::Addrish;

trait Visitor {
    type Value;
    fn value() -> Self::Value;
}

struct EnumVisitor;

impl Visitor for EnumVisitor {
    type Value = Addrish;
    fn value() -> Addrish {
        Addrish(bump(2))
    }
}

fn main() {
    println!("{}", EnumVisitor::value().0);
}
