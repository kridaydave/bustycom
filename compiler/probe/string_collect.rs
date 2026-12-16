// Text gathered back out of a character iterator: the shape #1151 got wrong.
fn main() {
    let plain: String = "abc".chars().collect();
    let reversed: String = "abc".chars().rev().collect();
    let head: String = "abc".chars().take(2).collect();
    let tail: String = "abc".chars().skip(1).collect();
    println!("{plain} {reversed} {head} {tail}");
    println!("{} {}", plain.len(), plain.chars().count());
}
