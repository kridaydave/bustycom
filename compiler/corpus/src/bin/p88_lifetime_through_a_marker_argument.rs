// A lifetime carried through a **marker type's argument**: `Ref<'a, T>` stores it
// as `PhantomData<&'a T>`, so neither the parameter's syntax nor its fields show a
// `&` — and rustc still elides the returned `&u32` from it, because the declaration
// wrote a lifetime. That is the shape `anyhow`'s `ptr::Ref` has, and the E0106 rule
// refused it until the front end kept the fact that a declaration wrote a lifetime
// at all (`GenericsTree::has_lifetime`). `f` diverges, so it is declared and never
// called; the tuple form below is the same declaration written short.
use core::marker::PhantomData;

pub struct Ref<'a, T> {
    lifetime: PhantomData<&'a T>,
}

pub struct Short<'a, T>(T, PhantomData<&'a T>);

pub struct E {
    x: u32,
}

impl E {
    fn f(this: Ref<Self>) -> &u32 {
        let _ = this;
        loop {}
    }

    fn g(this: Short<Self>) -> &u32 {
        let _ = this;
        loop {}
    }
}

fn main() {
    let e = E { x: 7 };
    println!("{}", e.x);
}
