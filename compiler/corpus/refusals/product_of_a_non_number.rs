fn main() {
    let words = vec!["a".to_string(), "b".to_string()];
    let joined: String = words.iter().product();
    println!("{}", joined);
}
