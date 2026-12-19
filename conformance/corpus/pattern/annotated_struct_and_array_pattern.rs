// kind = "pass"
// stdout = "7 1 2 8 9\n"
// exit = 0
//
// TLDR: the annotation is a property of the pattern, not of the tuple shape: a
// struct pattern (`let S { x }: S = …;`), an array pattern
// (`let [a, b]: [i64; 2] = …;`) and a tuple read out of a *place*
// (`let (p, q): (i64, i64) = pair;`) all take a written type and run.
//
// Each of these was `BUSTY002` — the front end only read a type after a single
// name — and each is a shape a crate writes without thinking about it. The last
// one is the case that separates a checker from a parser: the initialiser is a
// place of the same type, so the pattern reads it twice over without moving
// anything, and the numbers still come out as rustc's.
// ---
struct S {
    x: i64,
}

fn main() {
    let S { x }: S = S { x: 7 };
    let [a, b]: [i64; 2] = [1, 2];
    let pair = (8, 9);
    let (p, q): (i64, i64) = pair;
    println!("{} {} {} {} {}", x, a, b, p, q);
}
