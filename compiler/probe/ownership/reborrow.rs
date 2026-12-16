// One `&mut` reborrowed through two calls, then read by the owner.
fn double(v: &mut Vec<i32>) {
    for slot in v.iter_mut() {
        *slot *= 2;
    }
}
fn push_one(v: &mut Vec<i32>) {
    v.push(1);
}
fn main() {
    let mut data = vec![1, 2, 3];
    double(&mut data);
    push_one(&mut data);
    let short: &mut Vec<i32> = &mut data;
    short.push(9);
    println!("{:?}", data);
}
