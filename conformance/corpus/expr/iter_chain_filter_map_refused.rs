// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// A chain through `filter_map` over a sequence whose element owns a buffer.
// rustc's closure takes `&String` and answers an `Option<usize>`, so one of the
// two items survives the filter. It was refused while this build's item was the
// string itself — reading a copy of the header out of the vector — and is a
// program now that a borrowed walk hands `&T` and `filter_map`'s step takes the
// payload of what the closure answers, skipping the `None`. Promoted from `refuse`
// when those two rules landed.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("ab"), String::from("c")];
    let n = v.iter().filter_map(|s| if s.len() > 1 { Some(s.len()) } else { None }).count();
    println!("{}", n);
}
