// kind = "pass"
// stdout = "2\n7\n0\n"
// exit = 0
// ---
// A variant pattern matched against a reference element of a tuple reads through
// it — rustc's default binding mode one level down — which is how proc-macro2's
// `Span::resolved_at` compares two spans: `match (self, other)` over `&Span` and
// `Span`.
enum E {
    Text(String),
    Num(u32),
}

fn pick(a: &E, b: &E) -> u32 {
    match (a, b) {
        (E::Text(x), E::Text(_y)) => x.len() as u32,
        (E::Num(n), E::Num(_m)) => *n,
        _ => 0,
    }
}

fn main() {
    let a = E::Text(String::from("ab"));
    let n = E::Num(7);
    println!("{}", pick(&a, &a));
    println!("{}", pick(&n, &n));
    println!("{}", pick(&a, &n));
}
