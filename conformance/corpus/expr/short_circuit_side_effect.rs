// kind = "pass"
// stdout = "a\nb\n---\nand skipped\nor short\n"
// exit = 0
//
// `&&` and `||` are control flow, not arithmetic: the right operand is a call
// that prints, and a correct build never reaches it — `false && rhs` and
// `true || rhs` both answer without evaluating `rhs`. An encoder that lowered
// both operands into one boolean expression, or that folded the pair into a
// bitwise `&`/`|` on the two results, prints the `rhs` line and still takes the
// same branch, so the line is the whole difference between this program and a
// miscompile.
// ---
fn note(tag: &'static str, value: bool) -> bool {
    println!("{}", tag);
    value
}

fn main() {
    let a = note("a", false);
    let b = note("b", true);
    println!("---");
    if a && note("and-rhs", true) {
        println!("and taken");
    } else {
        println!("and skipped");
    }
    if b || note("or-rhs", false) {
        println!("or short");
    } else {
        println!("or ran");
    }
}
