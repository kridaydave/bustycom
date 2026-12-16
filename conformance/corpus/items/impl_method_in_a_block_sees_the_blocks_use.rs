// kind = "pass"
// stdout = "3\n9\n"
// exit = 0
//
// An `impl` block's methods are declared where the block is, so a `use` beside the
// `impl` is a name its method signatures and its method bodies read — rustc gives
// the items a block declares the block's scope, and a method is one of the impl's
// items. The two `impl`s below are the two shapes: one a macro arm writes into a
// block, and one written in the block itself. `Addrish` is in the return type and
// `bump` is called in the body, so both lookups are exercised.
//
// Every one of these was `E0425 cannot find type 'Addrish': the return type of
// 'value'` here: registration stamped the block on the hoisted `impl` and never on
// the methods it declares, so the method's own signature scope held no block and a
// body's `use` was invisible to it — while the `impl`'s own `type Value = Addrish`
// beside it already resolved, which is what made the wall look like a macro defect.
// ---
mod lib {
    pub mod mynet {
        pub struct Addrish(pub u8);
    }
    pub fn bump(n: u8) -> u8 {
        n + 1
    }
}

trait Visitor {
    type Value;
    fn value() -> Self::Value;
}

macro_rules! decl {
    () => {
        struct EnumVisitor;
        impl Visitor for EnumVisitor {
            type Value = Addrish;
            fn value() -> Addrish {
                Addrish(bump(2))
            }
        }
    };
}

fn from_a_macro() -> u8 {
    {
        use crate::lib::mynet::Addrish;
        use crate::lib::bump;
        decl!();
        EnumVisitor::value().0
    }
}

fn written_here() -> u8 {
    {
        use crate::lib::mynet::Addrish;
        use crate::lib::bump;
        struct LocalVisitor;
        impl Visitor for LocalVisitor {
            type Value = Addrish;
            fn value() -> Addrish {
                Addrish(bump(8))
            }
        }
        LocalVisitor::value().0
    }
}

fn main() {
    println!("{}", from_a_macro());
    println!("{}", written_here());
}
