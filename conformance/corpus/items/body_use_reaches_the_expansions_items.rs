// kind = "pass"
// stdout = "3 1 3\n"
// exit = 0
//
// A `use` written in a body names the items a macro expansion declares in that
// body. rustc gives a block's names to the items the block declares, and an
// expansion is one of them, so serde_core's `deserialize_enum!` — invoked in the
// `else` arm of `Deserialize::deserialize` — reads the `use crate::lib::net::IpAddr;`
// written beside it when it binds `type Value = IpAddr`.
//
// Red on master's bustc, at the impl's associated type:
//
//     error[E0425]: cannot find type `Addrish` in this scope: the type `Value` binds
//
// The body's `use` was registered as a name of the `impl` block the method is
// written in, and the items the expansion declared are scoped to the *method* —
// so the name was nowhere on the chain the declared item walks. A free function
// was unaffected, because there the body and the declaring item are one def.
//
// The three positions are here because they are three answers: a method body's
// `use` (the wall), a nested block's `use` (already worked, and must keep
// working), and a free function's (already worked). The two blocks in the impl
// each declare `E`, and each is reached only through its own name — an
// invocation's block is not another invocation's.
// ---
mod lib {
    pub mod mynet {
        pub struct Addrish(pub u8);
        pub struct Other(pub u8);
    }
}

macro_rules! decl {
    ($name:ident) => {
        struct E;
        impl E {
            fn value() -> $name {
                $name(3)
            }
            fn tag() -> u8 {
                1
            }
        }
    };
}

struct Holder;

impl Holder {
    fn in_a_method() -> u8 {
        use crate::lib::mynet::Addrish;
        decl!(Addrish);
        E::value().0
    }

    fn in_a_nested_block() -> u8 {
        {
            use crate::lib::mynet::Other;
            decl!(Other);
            E::tag()
        }
    }
}

fn in_a_function() -> u8 {
    use crate::lib::mynet::Addrish;
    decl!(Addrish);
    E::value().0
}

fn main() {
    println!("{} {} {}", Holder::in_a_method(), Holder::in_a_nested_block(), in_a_function());
}
