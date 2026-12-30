// kind = "pass"
// stdout = "true false false\n"
// exit = 0
//
// `Option<(A, Box<B>)>` equality, syn's `ExprBreak::label` / `expr` shape
// (gen/eq.rs:533): the tuple owns storage through a boxed member, so the tag is
// checked and each position is compared by reference, dereferencing the boxed
// position to its pointee's own `PartialEq::eq`. This build refused the
// comparison as BUSTY002 ("a comparison between two options of `(Else,
// Box<Expr>)`").
// ---
#[derive(PartialEq)]
struct Else { n: u8 }
#[derive(PartialEq)]
enum Expr { Next(Box<Expr>), Leaf(u8) }
fn same(a: &Option<(Else, Box<Expr>)>, b: &Option<(Else, Box<Expr>)>) -> bool { a == b }
fn main() {
    let x: Option<(Else, Box<Expr>)> = Some((Else { n: 1 }, Box::new(Expr::Leaf(2))));
    let y: Option<(Else, Box<Expr>)> = Some((Else { n: 1 }, Box::new(Expr::Leaf(2))));
    let z: Option<(Else, Box<Expr>)> = Some((Else { n: 1 }, Box::new(Expr::Leaf(3))));
    let n: Option<(Else, Box<Expr>)> = None;
    println!("{} {} {}", same(&x, &y), same(&x, &n), same(&x, &z));
}
