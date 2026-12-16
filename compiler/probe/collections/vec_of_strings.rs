// A `Vec<String>`: owned elements pushed, indexed, iterated and summed by length.
fn main() {
    let mut words: Vec<String> = Vec::new();
    words.push(String::from("alpha"));
    words.push(String::from("beta"));
    words.push("gamma".to_string());
    let mut total = 0;
    for w in &words {
        total += w.len();
    }
    println!("{} {} {}", words.len(), words[1], total);
    let upper_first = words[0].to_string();
    println!("{}", upper_first);
}
