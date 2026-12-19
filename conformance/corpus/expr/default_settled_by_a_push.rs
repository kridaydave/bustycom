// kind = "pass"
// stdout = "2 1\n"
// exit = 0
//
// TLDR: a deferred `let` is settled by a `push` into a vector whose element a *later*
// `push` names, and that is a settling use — rustc builds it, and so does this build.
// The binding's variable and the vector's element are one variable: neither is
// concrete when the first `push` reads them.
//
// This is the shape a rule that asks for a *concrete* type at the use gets wrong. It
// demanded a position that names the type outright, so a container's open element did
// not count and the program refused `E0790` — a sentence that says the program cannot
// be typed where rustc types it. What the rule is about is the operator: an operator
// reads its operands at a width and names nothing, so an operator-settled binding that
// no position ever names is refused. A binding settled through a vector's element was
// never touched by an operator, and the refusal case beside this one pins the other
// half: a `push` into a vector nothing ever annotates still refuses.
// ---
fn main() {
    let x = Default::default();
    let mut v = Vec::new();
    v.push(x);
    v.push(1u8);
    println!("{} {}", v.len(), v[1]);
}
