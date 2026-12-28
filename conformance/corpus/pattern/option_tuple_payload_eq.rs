// kind = "pass"
// stdout = "true false false true\n"
// exit = 0
//
// comparing two Options whose tuple payload has fields with their own
// PartialEq calls each field's eq on references into the option
// ---
struct Tok;
impl PartialEq for Tok {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
struct Expr {
    text: String,
}
impl PartialEq for Expr {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}
struct ConstParam {
    default: Option<(Tok, Expr)>,
}
impl PartialEq for ConstParam {
    fn eq(&self, other: &Self) -> bool {
        self.default == other.default
    }
}
fn main() {
    let a = ConstParam { default: Some((Tok, Expr { text: String::from("x") })) };
    let b = ConstParam { default: Some((Tok, Expr { text: String::from("x") })) };
    let c = ConstParam { default: Some((Tok, Expr { text: String::from("y") })) };
    let d = ConstParam { default: None };
    println!("{} {} {} {}", a == b, a == c, a == d, d == d);
}
