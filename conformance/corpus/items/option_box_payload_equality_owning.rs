// kind = "pass"
// stdout = "true false false\n"
// exit = 0
//
// `Option<Box<T>>` equality as syn derives it over `ExprBreak::expr`
// (gen/eq.rs:434): the payload owns its pointee, so the tags are compared and,
// when set, the boxed pointees through T's own `PartialEq::eq` by reference.
// This build refused the comparison as BUSTY002 ("a comparison between two
// options of `Box<Expr>`").
// ---
#[derive(PartialEq)]
struct Expr { n: u8 }
fn same(a: &Option<Box<Expr>>, b: &Option<Box<Expr>>) -> bool { a == b }
fn main() {
    let x: Option<Box<Expr>> = Some(Box::new(Expr { n: 1 }));
    let y: Option<Box<Expr>> = Some(Box::new(Expr { n: 1 }));
    let z: Option<Box<Expr>> = Some(Box::new(Expr { n: 2 }));
    let n: Option<Box<Expr>> = None;
    println!("{} {} {}", same(&x, &y), same(&x, &n), same(&x, &z));
}
