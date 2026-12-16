// `collect` into three target types from one sequence: `Vec<i32>`, `Vec<char>`, `String`.
fn main() {
    let squares: Vec<i32> = (1..=4).map(|n| n * n).collect();
    println!("{:?}", squares);
    let letters: Vec<char> = "hello".chars().collect();
    println!("{:?} {}", letters, letters.len());
    let joined: String = squares.iter().map(|n| n + 0).map(|_| 'x').collect();
    println!("{joined}");
}
