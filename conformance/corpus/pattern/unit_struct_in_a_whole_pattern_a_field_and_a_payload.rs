// kind = "pass"
// stdout = "1 2 3 7\n"
// exit = 0
//
// A unit struct's bare name is that value in every pattern position, and the
// three positions are pinned together here so a change to one cannot drift from
// the others: the whole pattern, a struct field and the payload of a `Some`.
// The payload is the one that was last to ask — read as a binding it matched
// every `Some`, which is why the arm below could take a value it does not name.
//
// The last line is the negative that keeps the rule honest: a name that
// resolves to nothing is a fresh binding, so `y => y` still binds and prints
// what it was handed.
// ---
struct P;

struct S {
    p: P,
}

fn main() {
    let p = P;
    let whole = match p {
        P => 1,
        _ => 0,
    };
    let s = S { p: P };
    let field = match s {
        S { p: P } => 2,
        _ => 0,
    };
    let o: Option<P> = Some(P);
    let payload = match o {
        Some(P) => 3,
        _ => 0,
    };
    let x = 7u8;
    let bound = match x {
        y => y,
    };
    println!("{whole} {field} {payload} {bound}");
}
