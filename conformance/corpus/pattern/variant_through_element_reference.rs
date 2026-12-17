// kind = "pass"
// stdout = "abcd\nnum pos\nmixed\n2\n"
// exit = 0
// ---
// A variant pattern matched against a reference element of a tuple reads through
// it — rustc's default binding mode one level down — which is how proc-macro2's
// `Span::resolved_at` compares two spans.
enum E {
    Text(String),
    Num(u32),
}

fn describe(a: &E, b: &E) -> String {
    let mut out = String::new();
    match (a, b) {
        (E::Text(x), E::Text(y)) => {
            out.push_str(x);
            out.push_str(y);
        }
        (E::Num(n), E::Num(_m)) => {
            out.push_str("num ");
            out.push_str(if *n > 0 { "pos" } else { "zero" });
        }
        _ => out.push_str("mixed"),
    }
    out
}

fn main() {
    let a = E::Text(String::from("ab"));
    let b = E::Text(String::from("cd"));
    println!("{}", describe(&a, &b));
    println!("{}", describe(&E::Num(7), &E::Num(8)));
    println!("{}", describe(&a, &E::Num(8)));
    println!("{:?}", match &a { E::Text(t) => t.len(), E::Num(_) => 0 });
}
