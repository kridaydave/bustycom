// kind = "pass"
// stdout = "4\n97 127\n3\n10\n4\n4 3\n322\n"
// exit = 0
//
// `include_bytes!` folds a file to a `&[u8; N]` whose length is the file's own:
// a byte string holding a zero byte and a DEL, indexed, passed as a `&[u8]` slice,
// and walked by index. The sum 322 is every byte of `a\0b\x7f`, so a byte the
// compiler dropped or NUL-terminated would change the number.
// ---
fn len_of(b: &[u8]) -> usize {
    b.len()
}

fn main() {
    let blob = include_bytes!("../docs/blob.rs");
    println!("{}", blob.len());
    println!("{} {}", blob[0], blob[3]);
    println!("{}", len_of(include_bytes!("../docs/two.rs")));
    let two = include_bytes!("../docs/two.rs");
    println!("{}", two[2]);
    let slice: &[u8] = blob;
    println!("{}", slice.len());
    println!("{} {}", include_bytes!("../docs/blob.rs").len(), b"abc".len());
    let mut sum = 0u64;
    let mut i = 0;
    while i < blob.len() {
        sum += blob[i] as u64;
        i += 1;
    }
    println!("{}", sum);
}
