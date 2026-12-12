// `include_str!` and `include_bytes!` read a file beside the invoking source at
// compile time: the text as a `&str` and the bytes as a `&[u8; N]`, exact — a
// file with and without a trailing newline, and a blob holding a zero byte.
fn main() {
    let a = include_str!("no_nl.txt");
    let b = include_str!("with_nl.txt");
    let blob = include_bytes!("blob.bin");
    println!("{} {} {}", a.len(), b.len(), blob.len());
    println!("{} {}", blob[0], blob[3]);
}
