// `for x in xs` where `xs: &Vec<i64>`: the reference is the vector, and a loop
// over it walks the vector's slice — rustc's `&Vec<T>: IntoIterator`.
fn total(xs: &Vec<i64>) -> i64 {
    let mut sum = 0;
    for x in xs {
        sum = sum + *x;
    }
    sum
}

pub fn main() {
    let mut xs: Vec<i64> = Vec::new();
    xs.push(5);
    println!("{}", total(&xs));
}
