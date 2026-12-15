// kind = "pass"
// stdout = "field a\nbase\na 7 9\n"
// exit = 0
//
// `S { a: f(), ..base() }` is a functional update: every field the literal
// writes is evaluated first, in the order written, and the base is evaluated
// after them — so `f` prints before `base` does. Every field the literal leaves
// out is taken from the base, which is what `..` means.
// ---
struct S {
    a: String,
    b: u8,
    c: u8,
}

fn field(name: &str) -> String {
    println!("{}", name);
    String::from("a")
}

fn base() -> S {
    println!("base");
    S {
        a: String::from("base"),
        b: 7,
        c: 9,
    }
}

fn main() {
    let s = S { a: field("field a"), ..base() };
    println!("{} {} {}", s.a, s.b, s.c);
}
