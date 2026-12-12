// kind = "pass"
// stdout = "Some([98, 97, 114]) None\n[98, 97, 114] 3\n2 [118, 101, 114, 98, 111, 115, 101]\n"
// exit = 0
//
// `Option<&[u8]>`: a byte slice's `strip_prefix` answers the bytes it walked, not a
// text view of them. The payload is read three ways — printed, read through a
// `match` binding, and carried out of a function — because the type it holds is
// what a caller can do with it. Master answered `Option<&str>`, which printed as a
// quoted string and could not be handed to anything wanting bytes.
// ---
fn strip<'a>(bytes: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    bytes.strip_prefix(prefix)
}

fn main() {
    let bytes: &[u8] = b"foobar";
    println!("{:?} {:?}", strip(bytes, b"foo"), strip(bytes, b"zz"));
    match strip(bytes, b"foo") {
        Some(rest) => println!("{:?} {}", rest, rest.len()),
        None => println!("none"),
    }
    let dashes: &[u8] = b"--verbose";
    let mut count = 0;
    let mut rest = dashes;
    while let Some(tail) = rest.strip_prefix(b"-") {
        count += 1;
        rest = tail;
    }
    println!("{} {:?}", count, rest);
}
