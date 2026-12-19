// kind = "pass"
// stdout = "1\n3\n"
// exit = 0
//
// A turbofish on an enum's own type with a variant path behind it:
// `E::<u8>::V(1)` is rustc's `<E<u8>>::V(1)`, and `m::P::<u8, u16>::V(1, 2)` is
// the same spelling through a module path with two parameters.
//
// The written list belongs to the type the constructor is reached through, not
// to the constructor, and this build refused both with a sentence about the
// function-item turbofish (`this build settles type arguments only for a
// function item`) on programs rustc compiles. The list is read as the type's
// here, exactly as `MaybeUninit::<u8>::uninit()` already reads one on an
// associated function, and the variant is constructed at that instantiation.
// ---
mod m {
    pub enum P<A, B> {
        V(A, B),
    }
}

enum E<T> {
    V(T),
}

fn main() {
    let e = E::<u8>::V(1);
    println!("{}", match e { E::V(x) => x });
    let p = m::P::<u8, u16>::V(1, 2);
    println!("{}", match p { m::P::V(a, b) => a as u16 + b });
}
