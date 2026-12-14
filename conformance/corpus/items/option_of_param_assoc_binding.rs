// kind = "pass"
// stdout = "absent none\nkept 4\n"
// exit = 0
//
// TLDR: an associated type binding to an option of the impl's own parameter
// resolves, and a generic caller reads through it.
//
// This is serde's `OptionVisitor` (`de/impls.rs`: `type Value` bound to
// `Option<T>`, inside `impl<'de, T> Visitor<'de> for OptionVisitor`). The binding is not a
// signature, so it is a separate read of the same predicate one file over: the
// payload goes through `Ty::Option`, the option of a bare parameter was refused by
// name, and the refusal landed on the binding rather than on the method that
// returns it. `drive` names the binding from outside (`V::Value`), so a binding
// that resolved but did not substitute is still a wall here.
// ---
use std::marker::PhantomData;

trait Visit {
    type Value;
    fn absent(&self) -> Self::Value;
    fn keep(&self, t: u8) -> Option<u8>;
}

struct OptionVisitor<T> {
    m: PhantomData<T>,
}

impl<T> Visit for OptionVisitor<T> {
    type Value = Option<T>;

    fn absent(&self) -> Option<T> {
        None
    }

    fn keep(&self, t: u8) -> Option<u8> {
        Some(t)
    }
}

fn drive<V: Visit>(v: &V) -> Option<u8> {
    v.keep(4)
}

fn main() {
    let v: OptionVisitor<u16> = OptionVisitor { m: PhantomData };
    match v.absent() {
        Some(x) => println!("absent {}", x),
        None => println!("absent none"),
    }
    match drive(&v) {
        Some(t) => println!("kept {}", t),
        None => println!("kept none"),
    }
}
