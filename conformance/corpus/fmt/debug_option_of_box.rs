// kind = "pass"
// stdout = "Some(Expr { n: 1 }) None\n"
// exit = 0
//
// `Debug` for `Option<Box<Expr>>`, which syn's generated Debug/eq code formats:
// a boxed payload prints through the pointee's own `Debug`, not as an address
// or a refusal. This build refused it as BUSTY002 ("formatting a
// `Option<Box<Expr>>` with `Debug` ... `Box<Expr>` is not one of them").
// ---
#[derive(Debug)]
struct Expr { n: u8 }
fn main() {
    let x: Option<Box<Expr>> = Some(Box::new(Expr { n: 1 }));
    let y: Option<Box<Expr>> = None;
    println!("{:?} {:?}", x, y);
}
