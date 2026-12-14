// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// A chain through `filter_map` over a sequence whose element owns a buffer.
// rustc's closure takes `&String` and answers an `Option<usize>`, so one of the
// two items survives the filter. This build's item is the string itself, so the
// chain is refused by name instead of reading a copy of the header out of the
// vector.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("ab"), String::from("c")];
    let n = v.iter().filter_map(|s| if s.len() > 1 { Some(s.len()) } else { None }).count();
    println!("{}", n);
}
