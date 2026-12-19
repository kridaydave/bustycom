// kind = "pass"
// stdout = "1\n34\nv7\nu\n9\n"
// exit = 0
//
// A constructor in a *value* position, with the neighbours that must not move.
// rustc gives a tuple struct's or a tuple variant's bare name a function item with
// no written declaration, so `map(Bytes)`, a `fn(..)` slot and a call through a
// binding all take one; this build has no symbol for a constructor, so the name
// becomes a closure that captures nothing and answers the struct.
//
// The neighbours: a **unit** struct named bare is a *value* of its own type and not
// a function at all, `Bytes(&[9])` is a call that has always worked, and
// `Vec<Bytes>` names the struct in a *type* position. A constructor with **no**
// fields (`struct P();`, `let p = P;`) stays refused — `compiler/corpus/refusals/
// tuple_struct_as_value.rs` and `paren_variant_as_value.rs` are that assertion, and
// this rule deliberately does not reach them.
// ---
struct Bytes<'a>(&'a [u8]);

struct Pair(u8, u8);

struct U;

enum E {
    V(u8),
    W,
}

fn main() {
    let v: Vec<&[u8]> = vec![&[1u8, 2], &[3u8]];
    let out: Vec<Bytes> = v.into_iter().map(Bytes).collect();
    println!("{}", out[0].0[0]);
    let f: fn(u8, u8) -> Pair = Pair;
    let p = f(3, 4);
    println!("{}{}", p.0, p.1);
    let g: fn(u8) -> E = E::V;
    match g(7) {
        E::V(x) => println!("v{}", x),
        E::W => println!("w"),
    }
    let u = U;
    let _ = u;
    println!("u");
    let b = Bytes(&[9u8]);
    println!("{}", b.0[0]);
}
