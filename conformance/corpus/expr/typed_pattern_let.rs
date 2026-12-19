// kind = "pass"
// stdout = "1 2\n"
// exit = 0
//
// A type annotation on a binding pattern. The pattern itself (`[x, y]`, `Some(x)`)
// was lowered and the annotation was refused by name rather than checked and
// dropped, so this was a `refuse` row: rustc runs the program and this build said
// `BUSTY002`.
//
// It is promoted in place rather than renamed. The annotation was never a missing
// mechanism behind the pattern path — the checker had read a `LetPatStmt`'s type
// since that path landed — and once both front ends stopped refusing a pattern
// that carries one, `let [x, y]: [i64; 2] = a;` takes the type against the
// initialiser's and prints what rustc prints.
// ---
fn main() {
    let a = [1i64, 2];
    let [x, y]: [i64; 2] = a;
    println!("{x} {y}");
}
