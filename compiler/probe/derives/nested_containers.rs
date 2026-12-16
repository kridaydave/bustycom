// A derived struct whose fields are containers: Debug and Clone reach inside them.
#[derive(Debug, Clone, PartialEq)]
struct Bundle {
    names: Vec<String>,
    count: Option<i32>,
    tag: (u8, char),
}
fn main() {
    let original = Bundle {
        names: vec![String::from("a"), String::from("b")],
        count: Some(3),
        tag: (7, 'z'),
    };
    let copy = original.clone();
    println!("{:?}", original);
    println!("{}", original == copy);
    println!("{} {:?}", copy.names.len(), copy.count);
    let empty = Bundle {
        names: Vec::new(),
        count: None,
        tag: (0, 'q'),
    };
    println!("{:?}", empty);
}
