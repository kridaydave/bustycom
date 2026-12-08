// The same bound reached through a type: a parameter whose array is longer than
// this build lays out.
fn first(a: [i64; 2000000]) -> i64 {
    a[0]
}

fn main() {
    println!("{}", first([0; 2000000]));
}
