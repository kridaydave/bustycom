// kind = "pass"
// stdout = "10 20\n7 8 9\nmany 10 20\nempty\none 10\ntwo 10 20\ntwo 20 30\n"
// exit = 0
//
// Slice patterns: `[]`, `[only]`, `[first, second]` and `[first, second, ..]` as
// `match` arms over a `&[i64]`, each with a length test of its own, and two
// irrefutable array patterns in a `let` — `[a, b, ..]` and one that names all
// three elements — read back by value. The trailing `_` arm is unreachable in
// rustc's reading of these four and required by this build's, which does not
// know a slice's length is covered.
// ---
fn classify(s: &[i64]) {
    match s {
        [] => println!("empty"),
        [only] => println!("one {only}"),
        [first, second] => println!("two {first} {second}"),
        [first, second, ..] => println!("many {first} {second}"),
        _ => println!("none"),
    }
}

fn main() {
    let data = [10i64, 20, 30, 40];
    let [a, b, ..] = data;
    println!("{a} {b}");

    let full = [7i64, 8, 9];
    let [p, q, r] = full;
    println!("{p} {q} {r}");

    classify(&data[..]);
    classify(&data[..0]);
    classify(&data[..1]);
    classify(&data[..2]);
    classify(&data[1..3]);
}
