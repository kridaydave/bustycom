// `&&` and `||` must not evaluate their right-hand side once the answer is
// decided, and a call is the only way to see that: each `loud_*` prints when it
// runs, so rustc's stdout is the evaluation order and nothing else.
fn loud_true() -> bool {
    println!("true!");
    true
}

fn loud_false() -> bool {
    println!("false!");
    false
}

fn main() {
    if loud_false() && loud_true() {
        println!("and taken");
    } else {
        println!("and not taken");
    }
    if loud_true() || loud_false() {
        println!("or taken");
    } else {
        println!("or not taken");
    }
    if !loud_false() {
        println!("not");
    }
    let both = loud_true() && loud_true();
    println!("both {}", 1);
    let either = loud_false() || loud_true();
    println!("either {}", 0);
    if both && either {
        println!("all");
    }
}
