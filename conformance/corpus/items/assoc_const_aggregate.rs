// kind = "pass"
// stdout = "true\n0\n0\n0\n3\n1 0\n"
// exit = 0
//
// An associated constant whose initialiser is not arithmetic: an enum variant, a
// struct literal, a tuple-struct literal, and a struct literal holding an empty
// `Vec`. rustc builds each of these at the constant and copies the value at every
// read; there is nothing to fold, so the value is built where it is read and the
// reads below are what the copy has to keep: the variant compares equal, the `Vec`
// starts empty, a length reads the field, and a write to a copy of a `Vec` constant
// leaves the next read of the constant empty.
//
// `Point::N` is the same capability asked for in the other position a constant can
// be read — a repeat length — which is the one place its value has to be known
// before anything is built.
// ---
#[derive(PartialEq)]
enum Op {
    Caret,
    Exact,
}

impl Op {
    const DEFAULT: Self = Op::Caret;
}

struct Req {
    comparators: Vec<i64>,
}

impl Req {
    const STAR: Self = Req {
        comparators: Vec::new(),
    };
}

struct Id(&'static str);

impl Id {
    const EMPTY: Self = Id("");
}

struct Point {
    x: i64,
    y: i64,
}

impl Point {
    const ORIGIN: Self = Point { x: 0, y: 0 };
    const N: usize = 3;
}

fn main() {
    println!("{}", Op::DEFAULT == Op::Caret);

    let star = Req::STAR;
    println!("{}", star.comparators.len());

    let empty = Id::EMPTY;
    println!("{}", empty.0.len());

    let origin = Point::ORIGIN;
    println!("{}", origin.x + origin.y);

    let grid = [0u8; Point::N];
    println!("{}", grid.len());

    let mut grown = Req::STAR;
    grown.comparators.push(7);
    let again = Req::STAR;
    println!("{} {}", grown.comparators.len(), again.comparators.len());
}
