// kind = "pass"
// stdout = "0 0\n3 3\n"
// exit = 0
//
// A `const` read twice. A constant is a value, not a binding: rustc copies it at
// every use, so the second read is a second value and not a use of something the
// first read consumed. This build materialises each constant into one local of the
// body, so both reads named one binding and the second was `E0382: borrow of moved
// value` — a wrong refusal on ordinary code, and the shape a crate hits the moment
// it names a constant twice.
//
// `Pair` is deliberately not `Copy`: a `Copy` value could be read twice anyway, and
// the rule under test is the constant's, not the type's. A `static` is the other
// case and is *not* codeable here — rustc refuses to move out of one (E0507), so
// reading a static twice belongs to a refusal row rather than this program.
// ---
struct Pair {
    a: i64,
    b: i64,
}

const ORIGIN: Pair = Pair { a: 0, b: 0 };

const GREETING: &'static str = "abc";

fn main() {
    let x = ORIGIN;
    let y = ORIGIN;
    println!("{} {}", x.a, y.b);

    let p = GREETING;
    let q = GREETING;
    println!("{} {}", p.len(), q.len());
}
