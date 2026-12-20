// kind = "pass"
// stdout = "7\n[1, 2]\nSome(1)\n4\n[[9]]\n(1, 2)\n7\n[1]\n3\n"
// exit = 0
//
// `_` written where a body's type goes is a request that the position be
// inferred, not a name to look up. `let x: _ = 7u8;` is `let x = 7u8;` to rustc,
// and `let v: Vec<_> = vec![1u8]` names the vector and leaves the element to the
// initialiser — both are among the most common lines in Rust. This build refused
// every one of them with `E0425 cannot find type `_` in this scope`, which is a
// wrong refusal on ordinary code: a hole had reached the turbofish arm
// (`collect::<Vec<_>>()`, `expr/inferred_type_argument_in_a_turbofish.rs`) and
// not the annotation positions.
//
// The spellings below are one arm each of the same question, and every one of
// them is settled by the initialiser rather than by the annotation: a bare hole,
// a vector's element, an option's payload, a closure behind a hole, a hole inside
// a container inside a container, a tuple element, a reference whose pointee the
// initialiser names, a hole a *later* statement settles (`Vec::new()` then a
// `push`), and a partial turbofish `::<_, u8>` whose first argument is inferred.
// A hole with nothing anywhere to settle it is `errors/a_hole_with_nothing_to_infer.rs`,
// and a hole in an item's signature — the position rustc refuses — is
// `errors/a_hole_in_a_signature.rs`.
// ---
fn pick<T, U>(t: T, _u: U) -> T {
    t
}

fn main() {
    let x: _ = 7u8;
    println!("{x}");
    let v: Vec<_> = vec![1u8, 2u8];
    println!("{v:?}");
    let r: Option<_> = Some(1u8);
    println!("{r:?}");
    let f: _ = |n: u8| n + 1;
    println!("{}", f(3u8));
    let nested: Vec<Vec<_>> = vec![vec![9u8]];
    println!("{nested:?}");
    let pair: (_, u8) = (1u8, 2u8);
    println!("{pair:?}");
    let held = &7u8;
    let referred: &_ = &held;
    println!("{}", **referred);
    let mut grown: Vec<_> = Vec::new();
    grown.push(1u16);
    println!("{grown:?}");
    println!("{}", pick::<_, u8>(3u8, 4u8));
}
