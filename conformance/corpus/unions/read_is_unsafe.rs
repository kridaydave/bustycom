// kind = "error"
// code = "E0133"
//
// Reading a union field outside an `unsafe` block: which field is live is not in
// the type, so rustc's `E0133` is the only thing between a program and reading
// bytes it never wrote. The write above the read is deliberately *not* in a block —
// a write initialises bytes and needs no promise — so a build that refused the
// whole union or accepted the read both fail this case.
// ---
union U {
    a: u32,
    b: f32,
}

fn main() {
    let mut u = U { a: 1 };
    u.b = 1.5;
    println!("{}", u.b);
}
