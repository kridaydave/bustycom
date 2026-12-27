// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A call argument is a deref-coercion site: `take(r)` where `r: &Box<u8>` at a
// `&u8` parameter is rustc's `&*r`. syn's `print_expr_break` passes a
// `&Box<Expr>` pattern binding to a function expecting `&Expr`.
// ---
fn take(value: &u8) -> u8 {
    *value
}

fn main() {
    let b = Box::new(3u8);
    let r: &Box<u8> = &b;
    println!("{}", take(r));
}
