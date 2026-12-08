// kind = "pass"
// stdout = "10\n10\n6\n"
// exit = 0
// ---
// A `&mut [T]` parameter written through its index, and `&mut arr` coercing to it.
fn fill(s: &mut [i32], value: i32) {
    let mut i = 0;
    while i < s.len() {
        s[i] = value + 1;
        i = i + 1;
    }
}

fn main() {
    let mut a = [0; 3];
    fill(&mut a, 9);
    println!("{}", a[0]);
    println!("{}", a[2]);
    let mut b = [1, 1, 1];
    b[1] = 5;
    fill(&mut b, 2);
    println!("{}", b[1] + b[0]);
}
