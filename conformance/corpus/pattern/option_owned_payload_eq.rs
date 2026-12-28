// kind = "pass"
// stdout = "true false\n"
// exit = 0
//
// comparing two Option values whose payload owns storage calls the payload's
// own PartialEq on references rather than copying the payload out
// ---
struct LitStr {
    text: String,
}
impl PartialEq for LitStr {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}
struct Abi {
    name: Option<LitStr>,
}
impl PartialEq for Abi {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}
fn main() {
    let a = Abi { name: Some(LitStr { text: String::from("C") }) };
    let b = Abi { name: Some(LitStr { text: String::from("C") }) };
    let c = Abi { name: None };
    println!("{} {}", a == b, a == c);
}
