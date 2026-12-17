// kind = "pass"
// stdout = "true\nfalse\nfalse\n"
// exit = 0
// ---
fn has_bom(input: &[u8]) -> bool {
    input.len() >= 3 && &input[0..3] == b"\xef\xbb\xbf"
}

fn main() {
    println!("{}", has_bom(b"\xef\xbb\xbfname,age"));
    println!("{}", has_bom(b"name,age"));
    println!("{}", has_bom(b""));
}
