// kind = "pass"
// stdout = "2\n3 c\n"
// exit = 0
//
// `Vec::extend_from_slice` appends a slice's elements through the copy block
// ---
fn main() {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice("ab".as_bytes());
    println!("{}", out.len());
    let ch = 'c';
    out.extend_from_slice(ch.encode_utf8(&mut [0u8; 4]).as_bytes());
    println!("{} {}", out.len(), out[2] as char);
}
