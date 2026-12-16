// kind = "pass"
// stdout = "7 9 hello world 5\n"
// exit = 0
//
// `unwrap_unchecked` is the payload read with no test of the discriminant: the
// `unsafe` block is the caller's promise that the `Some`/`Ok` arm is the one
// taken. Both spellings answer the payload the variant holds — the number, and
// the string, whose ownership has to leave the option or the slot would free the
// buffer the answer now holds. The borrowed spelling is the address itself.
// ---
fn main() {
    let r: Result<usize, u8> = Ok(7);
    let o: Option<usize> = Some(9);
    let a = unsafe { r.unwrap_unchecked() };
    let b = unsafe { o.unwrap_unchecked() };
    let rs: Result<String, u8> = Ok(String::from("hello"));
    let os: Option<String> = Some(String::from("world"));
    let c = unsafe { rs.unwrap_unchecked() };
    let d = unsafe { os.unwrap_unchecked() };
    let v = 5u8;
    let op: Option<&u8> = Some(&v);
    let e = unsafe { op.unwrap_unchecked() };
    println!("{} {} {} {} {}", a, b, c, d, *e);
}
