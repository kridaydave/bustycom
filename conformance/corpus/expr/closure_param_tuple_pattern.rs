// kind = "pass"
// stdout = "2\n7\n12\ntrail 9\nsum 6\n"
// exit = 0
//
// A closure parameter is a pattern, not a name: `|(_, b)| b` destructures the
// argument it is called with. This is `proc-macro2`'s own shape at
// `src/parse.rs:583`, `bytes.next().map(|(_, b)| b)`, where the parameter's type
// comes from the expected `Fn` signature rather than from the source — the
// parameter is written as a tuple pattern with no annotation at all.
//
// The parameter goes through the same pattern parser every `match` arm and `let`
// uses, so the shapes below are not cases of their own: a tuple pattern with an
// annotation, a nested tuple inside a tuple, a `&(_, second)` reference pattern in
// a chain, and a tuple pattern read through a second closure's parameter.
//
// `|(_, b): (u8, u8)|` is the reduced form of the wall: the parenthesis that made
// this a pattern rather than a binding is all that refused it before.
// ---
fn main() {
    let second = |(_, b): (u8, u8)| b;
    println!("{}", second((1, 2)));

    let sum = |(a, b): (u8, u8)| a + b;
    println!("{}", sum((3, 4)));

    let nested = |(a, (b, c)): (u8, (u8, u8))| a + b + c;
    println!("{}", nested((5, (3, 4))));

    let pairs = [(1u8, 9u8), (2, 3)];
    let last = pairs.iter().map(|&(_, second)| second).fold(0u8, |acc, n| acc.max(n));
    println!("trail {}", last);

    let total = |(a, b): (i64, i64)| a + b;
    let inner = |pair: (i64, i64)| total(pair);
    println!("sum {}", inner((2, 4)));
}
