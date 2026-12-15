// kind = "pass"
// stdout = "1\n2\n1\n5\n4\n"
// exit = 0
//
// `S { a, .. }`: a struct pattern that names some fields and lets the rest go. The
// fields it does not name are neither bound nor moved, which is what makes the
// spelling the ordinary way to peek at one field of a struct that has many. All
// four positions — a `let`, a `match`, an `if let` and a named enum variant — and
// the same pattern over a struct whose other field owns a `String`, so the partial
// binding does not take the whole value.
// ---
struct Point {
    x: u8,
    y: u8,
    z: u8,
}

struct Owned {
    name: String,
    len: u8,
}

enum E {
    A { x: u8, y: u8 },
    B,
}

fn main() {
    let p = Point { x: 1, y: 2, z: 3 };
    let Point { x, .. } = p; // the shape, in a `let`
    println!("{}", x);
    let q = Point { x: 4, y: 2, z: 3 };
    match q { Point { y, .. } => println!("{}", y) }
    let r = Point { x: 1, y: 8, z: 3 };
    if let Point { x, .. } = r { println!("{}", x); }
    let e = E::A { x: 5, y: 6 };
    match e { E::A { x, .. } => println!("{}", x), E::B => println!("b") }
    let o = Owned { name: String::from("kept"), len: 4 };
    let Owned { len, .. } = o;
    println!("{}", len + 0);
}
