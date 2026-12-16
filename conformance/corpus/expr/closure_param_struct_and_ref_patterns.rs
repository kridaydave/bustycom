// kind = "pass"
// stdout = "6\n10\n30\n14\n9\n7\n"
// exit = 0
//
// The four parameter-pattern shapes beside the tuple: a struct pattern binding one
// named field and leaving the rest with `..`, a `mut` name that the body writes,
// a `ref` binding inside a tuple, and `&(a, b)` over a reference parameter — the
// last reads the pointee rather than the reference, which is the same rule rustc
// applies to `let &(a, b) = pair;`.
//
// A parameter written as one plain binding is still the local itself, so nothing
// here changes what `|x: u8|` costs; only a parameter whose pattern binds more
// than one place takes a `let` in front of the body.
// ---
struct Pair {
    left: u8,
    right: u8,
}

fn main() {
    let right_of = |Pair { left: _, right }: Pair| right;
    println!("{}", right_of(Pair { left: 5, right: 6 }));

    let bump = |mut n: u8| {
        n += 1;
        n
    };
    println!("{}", bump(9));

    let borrowed = |(ref a, b): (u8, u8)| u16::from(*a) + u16::from(b);
    println!("{}", borrowed((10, 20)));

    let pair_ref = |&(a, b): &(u8, u8)| a * b;
    println!("{}", pair_ref(&(2, 7)));

    let deep = |(a, Pair { left: b, .. }): (u8, Pair)| u32::from(a) + u32::from(b);
    println!("{}", deep((4, Pair { left: 5, right: 6 })));

    let scaled = |(a, b): (u8, u8)| a * b + 1;
    println!("{}", scaled((2, 3)));
}
