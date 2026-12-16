// `Vec<String>` walked and indexed without taking an element out of it.
fn main() {
    let mut words: Vec<String> = Vec::new();
    words.push(String::from("alpha"));
    words.push(String::from("beta"));
    let mut total = 0;
    for w in &words {
        total += w.len();
    }
    println!("{} {} {}", words.len(), words[1], total);
    println!("{}", words[0].len());
    let refs: Vec<&String> = words.iter().collect();
    println!("{}", refs.len());
}
