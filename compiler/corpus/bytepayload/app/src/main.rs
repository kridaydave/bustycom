fn main() {
    let bytes: &[u8] = b"--verbose";
    println!("{:?}", dep::after_prefix(bytes, b"--"));
    println!("{:?}", dep::after_prefix(bytes, b"zz"));
    println!("{:?}", dep::rest_after_dashes(bytes));
    println!("{:?}", dep::after_prefix(b"", b"x"));
}
