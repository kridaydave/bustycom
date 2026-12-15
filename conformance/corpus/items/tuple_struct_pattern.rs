// kind = "pass"
// stdout = "1 2 3\n9\n1 2\n"
// exit = 0
//
// A tuple struct's pattern names its fields by position — in a `let`, in a
// `match` arm and in an `if let`. Each position is the slot a struct pattern
// reaches by name, so the tree and the lowering are the struct's and only the
// spelling differs. All three were refused by name as "a tuple struct pattern".
// ---
struct Pair(u8, u8, u8);
struct Wrap(u8);
struct Point(u8, u8);

fn main() {
    let p = Pair(1, 2, 3);
    let Pair(a, b, c) = p;
    println!("{} {} {}", a, b, c);
    let w = Wrap(9);
    match w { Wrap(n) => println!("{}", n) }
    let q = Point(1, 2);
    if let Point(x, y) = q { println!("{} {}", x, y); }
}
