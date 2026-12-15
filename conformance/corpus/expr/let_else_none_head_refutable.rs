// kind = "pass"
// stdout = "some\n"
// exit = 0
//
// A refutable head in `let … else` is legal — that is what the clause is for — so
// a `None` head with an `else` clause, over `Some(3)`, runs the clause and reaches
// no binding. The constructor-name refusal is about names no binding may take, not
// about a pattern that fails to match.
// ---
fn main() {
    let a: Option<u8> = Some(3);
    let None = a else { println!("some"); return; };
    println!("none");
}
