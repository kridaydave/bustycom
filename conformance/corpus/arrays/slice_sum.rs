// kind = "pass"
// stdout = "14\n14\n5\n"
// exit = 0
// ---
// A `&[T]` parameter and a `for` loop over it.
fn sum(s: &[i32]) -> i32 {
    let mut total = 0;
    for x in s {
        total = total + x;
    }
    total
}

fn main() {
    let a = [3, 1, 4, 1, 5];
    println!("{}", sum(&a));
    let s = &a;
    println!("{}", sum(s));
    println!("{}", s.len());
}
