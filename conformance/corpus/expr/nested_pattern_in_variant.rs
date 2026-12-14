// kind = "pass"
// stdout = "12 105\n9 -1 -2\n"
// exit = 0
//
// Nested patterns in a `match`: a tuple pattern inside a variant (`E::A(a, b)`), a
// struct-variant's named fields, and a variant pattern inside an `Option`'s payload
// (`Some(Ok(v))`). `proc-macro2` writes the first shape as `Ok((rest, _))`. The
// second half of the row is exhaustiveness: `Some(Ok(v))`, `Some(Err(()))` and `None`
// cover the type between them, so the match compiles where per-arm covers alone
// would answer `E0004 Some(_) not covered`. Every line is what rustc prints.
// ---
enum E {
    A(i32, i32),
    B { x: i32 },
    C,
}

fn pick(e: E) -> i32 {
    match e {
        E::A(a, b) => a * b,
        E::B { x } => x + 100,
        E::C => 0,
    }
}

fn nested(o: Option<Result<i32, ()>>) -> i32 {
    match o {
        Some(Ok(v)) => v,
        Some(Err(())) => -1,
        None => -2,
    }
}

fn main() {
    println!("{} {}", pick(E::A(3, 4)), pick(E::B { x: 5 }));
    println!("{} {} {}", nested(Some(Ok(9))), nested(Some(Err(()))), nested(None));
}
