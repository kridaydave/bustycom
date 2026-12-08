// kind = "pass"
// stdout = "3\n12\n9\n3\n15\n"
// exit = 0
// ---
// `&a[..b]`, `&a[a..]`, `&a[a..b]`, `&a[a..=b]` and `&a[..]`.
fn sum(s: &[i32]) -> i32 {
    let mut total = 0;
    for x in s {
        total = total + x;
    }
    total
}

fn main() {
    let a = [1, 2, 3, 4, 5];
    println!("{}", sum(&a[..2]));
    println!("{}", sum(&a[2..]));
    println!("{}", sum(&a[1..4]));
    println!("{}", sum(&a[0..=1]));
    println!("{}", sum(&a[..]));
}
