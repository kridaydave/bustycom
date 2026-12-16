// `?` inside a function that returns `Result`, `map_err` and `unwrap_or_else` beside it.
fn sum_two(left: &str, right: &str) -> Result<i32, String> {
    let a: i32 = left.parse().map_err(|_| {
        let mut message = String::from("left: ");
        message.push_str(left);
        message
    })?;
    let b: i32 = right.parse().map_err(|_| String::from("right is not a number"))?;
    Ok(a + b)
}
fn main() {
    println!("{:?}", sum_two("2", "3"));
    println!("{:?}", sum_two("x", "3"));
    println!("{:?}", sum_two("2", "y"));
    let fallback = sum_two("a", "b").unwrap_or_else(|why| {
        println!("failed: {why}");
        0
    });
    println!("{fallback}");
}
