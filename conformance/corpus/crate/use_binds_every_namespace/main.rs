// kind = "pass"
// stdout = "3 3\n"
// exit = 0
//
// A module that holds one name in two namespaces — a re-exported type and a declared
// function — and a `use` of that name from another module: the `use` binds both, so
// the field's `Ident` is the type while the call's `Ident` is the function. Only the
// value is registered when the fixpoint starts, so a `use` settled in the first round
// bound the function alone and every type use of the name was `E0573`.
//
// The two numbers are the field read and the constructed value, because a build that
// bound one namespace would answer one and refuse the other.
// ---
mod a {
    pub struct Ident {
        pub name: u8,
    }
}

mod re {
    pub use crate::a::Ident;

    pub fn Ident() -> Ident {
        Ident { name: 3 }
    }
}

use re::Ident;

struct Variant {
    ident: Ident,
}

fn main() {
    let held = Variant { ident: Ident { name: 3 } };
    let made = Variant { ident: re::Ident() };
    println!("{} {}", held.ident.name, made.ident.name);
}
