// kind = "pass"
// stdout = "true\ntrue\n2\n"
// exit = 0
//
// A `&&place` written as a `println!` argument. The macro's arguments are read
// back from the invocation's own bytes by the zero-`syn` body parser, so the
// leading `&&` was refused here while the same bytes in an ordinary statement
// position parsed — the fallback never ran, because the invocation itself parsed.
// The refusal said so: `a `println!` whose arguments are not expressions, because
// expected an expression, found `&&``.
//
// `expr/a_double_borrow_at_expression_start.rs` is the same token in statement
// position; this file is the arm that had no `syn` behind it.
// ---
fn main() {
    let b = true;
    let x = 2i32;
    println!("{}", &&b);
    println!("{}", &&b == &&true);
    let w = &&x;
    println!("{}", **w);
}
