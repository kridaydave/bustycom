// kind = "pass"
// stdout = "7 3 70 4\n42 500\n"
// exit = 0
//
// A struct's type parameter with a default, written three ways: omitted so the
// declaration's own type fills the position, given explicitly beside the argument
// before it, and - the case that says the fill is a *substitution* and not a
// lookup - a default that names an earlier parameter of the same item, so
// `Same<i64>` is `Same<i64, i64>` and `Same<u8, i64>` is not. The marker struct
// carries a field so a wrong fill cannot pass as a unit type, and the last line
// prints a value that only fits if the second parameter really is `i64`.
// ---
struct Mark {
    n: i64,
}

struct Pair<T, S = Mark> {
    first: T,
    second: S,
}

struct Same<T, S = T> {
    a: T,
    b: S,
}

fn main() {
    let a: Pair<u8> = Pair { first: 7, second: Mark { n: 3 } };
    let b: Pair<i64, Mark> = Pair { first: 70, second: Mark { n: 4 } };
    println!("{} {} {} {}", a.first, a.second.n, b.first, b.second.n);
    let s: Same<i64> = Same { a: 40, b: 2 };
    let t: Same<u8, i64> = Same { a: 1, b: 500 };
    println!("{} {}", s.a + s.b, t.b);
}
