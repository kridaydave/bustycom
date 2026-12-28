// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// a tuple variant with more than one field is covered by arms that between
// them cover each column
// ---
enum Stmt {
    Expr(u8, Option<u8>),
    Macro(u8),
    Local(u8),
    Item(u8),
}
fn classify(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Expr(_, None) => true,
        Stmt::Macro(_) => false,
        Stmt::Local(_) | Stmt::Item(_) | Stmt::Expr(_, Some(_)) => false,
    }
}
fn main() {
    println!("{}", classify(&Stmt::Expr(1, None)));
}
