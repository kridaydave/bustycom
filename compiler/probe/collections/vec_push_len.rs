// A `Vec` grown by `push`, indexed, then read back: length and element order survive.
fn main() {
    let mut v: Vec<i32> = Vec::new();
    for i in 0..5 {
        v.push(i * i);
    }
    v.push(100);
    println!("{} {} {}", v.len(), v[0], v[v.len() - 1]);
    let mut total = 0;
    for x in &v {
        total += *x;
    }
    println!("{total}");
    let head: Vec<i32> = v.iter().take(3).map(|x| *x).collect();
    println!("{:?}", head);
}
