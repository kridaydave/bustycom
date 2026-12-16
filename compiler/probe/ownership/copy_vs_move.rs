// A `Copy` value survives its use; an owned `String` travels into the callee and back.
fn consume(mut s: String) -> String {
    s.push('!');
    s
}
fn add_one(mut n: i32) -> i32 {
    n += 1;
    n
}
fn main() {
    let n = 5;
    let m = add_one(n);
    println!("{} {}", n, m);
    let text = String::from("hi");
    let louder = consume(text);
    println!("{}", louder);
}
