fn main() {
    let a = ["x".to_string()];
    let v: Vec<String> = a.into_iter().map(|s| s);
    println!("{}", v.len());
}
