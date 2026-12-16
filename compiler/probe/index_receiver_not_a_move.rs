// A `&self` method's receiver is borrowed where it sits, so an index receiver is
// not a move: `to_string`, `clone`, `len`, `as_str` and `as_bytes` all read the
// element the sequence still owns. The last block is the control — `let a = v[0]`
// takes the element out and must stay refused, so this file proves the arm asks
// the receiver's kind rather than "is this an index".
fn main() {
    let words: Vec<String> = vec![String::from("ab"), String::from("cde")];
    println!("{}", words[0].to_string());
    println!("{}", words[0].clone());
    println!("{}", words[0].len());
    println!("{}", words[0].as_str());
    let boxed: Box<Vec<String>> = Box::new(vec![String::from("xy")]);
    println!("{}", (*boxed)[0].to_string());
    let arr: [String; 2] = [String::from("p"), String::from("q")];
    println!("{}", arr[0].to_string());
    println!("{}", words[1]);
}
