// The coercions every function signature asks for: &Vec to &[T], &String to &str,
// &mut to &, and a shared reference read through.
fn width(slice: &[i32]) -> usize {
    slice.len()
}

fn shout(s: &str) -> String {
    s.to_string()
}

fn bump(value: &mut i32) {
    *value += 1;
}

fn read(value: &i32) -> i32 {
    *value
}

fn main() {
    let v = vec![1, 2, 3];
    println!("{}", width(&v));
    let owned = String::from("abcd");
    println!("{}", shout(&owned));
    let mut n = 41;
    bump(&mut n);
    println!("{}", n);
    let shared = &n;
    println!("{}", read(shared));
    let first = &v[0];
    println!("{}", first);
}
