// `?` inside a function that returns `Option`, and the callers that unwrap it.
fn first_even(values: &[i32]) -> Option<i32> {
    let found = values.iter().find(|n| **n % 2 == 0)?;
    Some(*found)
}
fn doubled_first_even(values: &[i32]) -> Option<i32> {
    let n = first_even(values)?;
    Some(n * 2)
}
fn main() {
    println!("{:?}", doubled_first_even(&[1, 3, 4, 6]));
    println!("{:?}", doubled_first_even(&[1, 3, 5]));
    println!("{:?}", first_even(&[]).unwrap_or(-1));
}
