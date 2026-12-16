// kind = "error"
// code = "E0425"
//
// The direction the fix must not take with it: a block that does not import
// `Addrish` declares the `impl`, and its methods must not resolve the name from a
// `use` written somewhere else. rustc refuses this program, and a build that gave
// a hoisted `impl`'s methods the *module's* imports instead of the block's would
// compile it.
//
// `impl_method_in_a_block_sees_the_blocks_use.rs` is the same program with the two
// `use` declarations restored.
// ---
mod lib {
    pub mod mynet {
        pub struct Addrish(pub u8);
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
                Addrish(3)
            }
        }
    };
}

fn run() -> u8 {
    {
        decl!();
        EnumVisitor::value().0
    }
}

fn main() {
    println!("{}", run());
}
