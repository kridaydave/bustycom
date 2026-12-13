// kind = "pass"
// stdout = "7 3\n11\n2\n"
// exit = 0
//
// `fn first_of<T: Copy>(s: &[T])` called with `&v`, where `v` is a `Vec`: the slice's
// element is the callee's open parameter, and the argument is a `Vec` whose own
// element names it, so the two have to *unify* rather than compare equal. They were
// compared, the borrow was retyped to the slice instead of converted from it, and the
// value handed over was the address of the `Vec` struct with an uninitialised length —
// `3` came out as `140735176606200`, a different number on every build.
//
// The three rows are two element widths and a struct element through the length, so a
// conversion that views the wrong word cannot pass by reading a plausible number.
// ---
fn first_of<T: Copy>(s: &[T]) -> T {
    s[0]
}

fn total<T>(s: &[T]) -> usize {
    s.len()
}

struct P {
    a: i64,
    b: i64,
}

fn main() {
    let v = vec![7i64, 8, 9];
    println!("{} {}", first_of(&v), total(&v));
    let u: Vec<u8> = vec![11u8, 12];
    println!("{}", first_of(&u));
    let ps = vec![P { a: 3, b: 4 }, P { a: 5, b: 6 }];
    println!("{}", total(&ps));
}
