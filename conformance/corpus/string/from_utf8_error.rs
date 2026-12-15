// kind = "pass"
// stdout = "valid 1\nbytes 2\nback 2 255\ntruncated 0\n"
// exit = 0
//
// `String::from_utf8`'s failing half, and the `FromUtf8Error` it answers: the bytes come
// back through `as_bytes` and then `into_bytes`, and `utf8_error().valid_up_to()` is the
// offset the text stopped at. `valid 1` says the leading `a` was text and the `0xff` was
// not — a constructor that refused the whole buffer without checking would have to name
// 0, and one that accepted it would print `ok aÿ`. The last line is the truncated
// sequence `0xc3`, which is invalid at offset 0: a validator that only looks at the
// leading byte's width accepts it, and this line fails then. Every value here comes from
// a path a `from_utf8` that answers `Ok` for every input cannot reach.
// ---
fn main() {
    let mut bad: Vec<u8> = Vec::new();
    bad.push(97);
    bad.push(0xff);
    match String::from_utf8(bad) {
        Ok(s) => println!("ok {}", s),
        Err(e) => {
            println!("valid {}", e.utf8_error().valid_up_to());
            println!("bytes {}", e.as_bytes().len());
            let back = e.into_bytes();
            println!("back {} {}", back.len(), back[1]);
        }
    }
    let trunc: Vec<u8> = vec![0xc3];
    match String::from_utf8(trunc) {
        Ok(s) => println!("ok {}", s),
        Err(e) => println!("truncated {}", e.utf8_error().valid_up_to()),
    }
}
