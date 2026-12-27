// kind = "pass"
// stdout = "if 42\n"
// exit = 0
//
// `*n.else_branch.as_mut().unwrap().1 = Expr::If(42)`: the star's operand is a
// field of a call returning `&mut (…, Box<T>)`. The field is a place behind that
// reference, so the store writes through the box in place instead of trying to
// move the box out. syn writes `*prev.else_branch.as_mut().unwrap().1 =
// Expr::If(expr)`.
// ---
enum Expr {
    If(u32),
    Other(u32),
}

struct Node {
    else_branch: Option<(u8, Box<Expr>)>,
}

fn main() {
    let mut n = Node { else_branch: Some((1, Box::new(Expr::Other(0)))) };
    *n.else_branch.as_mut().unwrap().1 = Expr::If(42);
    let (_, boxed) = n.else_branch.take().unwrap();
    match *boxed {
        Expr::If(x) => println!("if {}", x),
        Expr::Other(x) => println!("other {}", x),
    }
}
