// kind = "pass"
// stdout = "4221 9 8\n"
// exit = 0
//
// Named-field struct patterns written by a transcriber: `let P { x, y: only }`
// with the colon form, `let P { a, .. }` with a rest, and `P { left, right }` as
// a struct-variant pattern in a `match` the same transcriber writes. The field a
// pattern names keeps its spelling while the binding it fills is the macro's own,
// so the caller's `tag` is untouched.
// ---
struct Inner { a: i64, b: i64 }
struct Outer { tag: i64, inner: i64 }
enum Kind { Pair { left: i64, right: i64 }, Empty }
macro_rules! walk {
    ($o:expr, $k:expr) => {{
        let Outer { tag, inner: only } = $o;
        let Inner { a, .. } = Inner { a: only, b: 0 };
        let rest = match $k {
            Kind::Pair { left, right } => left + right,
            Kind::Empty => 0,
        };
        tag + a * 10 + only * 100 + rest * 1000
    }};
}
fn main() {
    let tag = 9;
    let outer = Outer { tag: 1, inner: 2 };
    let kind = Kind::Pair { left: 4, right: 0 };
    println!("{} {} {}", walk!(outer, kind), tag, 8);
}
