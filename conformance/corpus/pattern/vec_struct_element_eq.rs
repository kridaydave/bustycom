// kind = "pass"
// stdout = "true false false\n"
// exit = 0
//
// comparing vectors whose elements are structs with their own PartialEq calls
// that impl on each element by reference
// ---
struct Attribute {
    name: String,
}
impl PartialEq for Attribute {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}
struct Item {
    attrs: Vec<Attribute>,
}
impl PartialEq for Item {
    fn eq(&self, other: &Self) -> bool {
        self.attrs == other.attrs
    }
}
fn main() {
    let a = Item { attrs: vec![Attribute { name: String::from("x") }] };
    let b = Item { attrs: vec![Attribute { name: String::from("x") }] };
    let c = Item { attrs: vec![Attribute { name: String::from("y") }] };
    println!("{} {} {}", a == b, a == c, a != b);
}
