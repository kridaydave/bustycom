// The annotated spelling of a predicate parameter: the corpus's control for the binding mode.
fn main() {
    let nums: Vec<i32> = (1..=9).collect();
    let found = nums.iter().find(|n: &&i32| **n > 4);
    println!("{:?}", found);
    let at = nums.iter().position(|n: &i32| *n == 6);
    println!("{:?}", at);
    let text: String = "hello world".chars().filter(|c: &char| *c != ' ').collect();
    println!("{text}");
}
