// Iterating a `&Vec<T>` borrows it, and this build's loop over a vector moves the
// vector's words instead. A `for` over a reference to a container is refused by
// name rather than compiled into a loop that frees the caller's buffer.
fn total(xs: &Vec<i64>) -> i64 {
    let mut sum = 0;
    for x in xs {
        sum = sum + *x;
    }
    sum
}

fn main() {
    let mut xs: Vec<i64> = Vec::new();
    xs.push(5);
    println!("{}", total(&xs));
}
