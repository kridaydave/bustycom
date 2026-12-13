// kind = "pass"
// stdout = "yes\nkept\n"
// exit = 0
//
// `&&` binds tighter than `||`, and both fold to the left. `false && true || true` is
// `(false && true) || true`, so the branch is taken; a parse that folded the right
// operand first would read it as `false && (true || true)` and take the other one.
// The second line is the mirror: `true || true && false` is `true || (true && false)`.
// ---
fn main() {
    let a = false;
    let b = true;
    let c = true;
    if a && b || c {
        println!("yes");
    } else {
        println!("no");
    }
    let keep = true;
    if keep || b && a {
        println!("kept");
    } else {
        println!("dropped");
    }
}
