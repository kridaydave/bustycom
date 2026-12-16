// `filter` hands its closure `&Item`, so ordinary code dereferences the parameter.
fn main() {
    let text: String = "hello world".chars().filter(|c| *c != ' ').collect();
    println!("{} {}", text, text.len());
    let v = vec![1, 2, 3, 4];
    let odd: Vec<i32> = v.iter().filter(|x| **x % 2 == 1).copied().collect();
    println!("{:?}", odd);
}
