// kind = "pass"
// stdout = "52 7\n"
// exit = 0
//
// a generic `where` clause whose type argument is an instantiation keeps the
// `?Sized` written beside it, so a `&str` argument is allowed
// ---
fn backslash_x<S>(s: &S) -> Option<(u8, &S)>
where
    S: core::ops::Index<core::ops::RangeFrom<usize>, Output = S> + AsRef<[u8]> + ?Sized,
{
    let b0 = s.as_ref()[0];
    Some((b0, &s[2..]))
}

fn main() {
    let s: &str = "4x7";
    let (b, rest) = backslash_x(s).unwrap();
    println!("{} {}", b, rest);
}
