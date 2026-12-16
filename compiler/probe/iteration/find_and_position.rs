// A search over a sequence: `find`, `position`, `any`, `all`, `count`, `take_while`.
fn main() {
    let nums: Vec<i32> = (1..=9).collect();
    let found = nums.iter().find(|n| **n > 4);
    println!("{:?}", found);
    let at = nums.iter().position(|n| *n == 6);
    println!("{:?}", at);
    println!("{} {} {}", nums.iter().any(|n| *n == 3), nums.iter().all(|n| *n > 0), nums.iter().filter(|n| **n % 3 == 0).count());
    let head: Vec<i32> = nums.iter().map(|n| *n).take_while(|n| *n < 4).collect();
    println!("{:?}", head);
}
