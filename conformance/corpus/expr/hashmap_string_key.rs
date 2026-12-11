// kind = "pass"
// stdout = "1\n2\n"
// exit = 0
// ---
use std::collections::HashMap;
fn main() {
    let mut m: HashMap<String, i64> = HashMap::new();
    m.insert("alpha".to_string(), 1);
    m.insert("beta".to_string(), 2);
    match m.get("alpha") { Some(v) => println!("{}", v), None => println!("none") }
    println!("{}", m.len());
}
