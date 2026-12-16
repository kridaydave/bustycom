// One `&mut` borrowed by two calls and then used by its owner.
fn push_one(v: &mut Vec<i32>) {
    v.push(1);
}
fn grow(v: &mut Vec<i32>, by: i32) {
    for _ in 0..by {
        v.push(0);
    }
}
fn main() {
    let mut data = vec![1, 2, 3];
    push_one(&mut data);
    grow(&mut data, 2);
    let short: &mut Vec<i32> = &mut data;
    short.push(9);
    println!("{:?} {}", data, data.len());
    let total = {
        let first = &data;
        first.iter().fold(0, |acc, n| acc + n)
    };
    println!("{total}");
}
