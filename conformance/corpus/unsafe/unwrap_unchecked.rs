// kind = "pass"
// stdout = "7 9 3\n"
// exit = 0
//
// `unwrap_unchecked` on both spellings: an `Option`'s payload read with the tag's
// promise taken on trust, and a `Result`'s `Ok` payload. The third line is the
// `TryFrom` the std surface returns, unwrapped without the error check.
//
// The `Option` half carries the number the *payload* holds rather than the tag:
// a lowering that read the tag as if it were the value would print `1` for the
// option, and one that read the payload at the wrong offset prints the tag.
// ---
fn main() {
    let o = Some(7u8);
    let r: Result<u8, String> = Ok(9);
    let a = unsafe { o.unwrap_unchecked() };
    let b = unsafe { r.unwrap_unchecked() };
    let c: usize = unsafe { usize::try_from(3isize).unwrap_unchecked() };
    println!("{} {} {}", a, b, c);
}
