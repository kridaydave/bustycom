// kind = "pass"
// stdout = "1\n1\n0\n0\n0\nshared 6\n"
// exit = 0
//
// One content, one address — and the content of a `&str` is its exact bytes. The
// same six bytes spelled `"shared"` and `b"shared"` are one array, the static over
// them is that array, and the near misses stay apart: an extra `!`, an extra NUL,
// and a NUL run against the `&str` are three different contents. rustc prints the
// same answers, so the terminator a `printf` format needs is the *use*'s rather
// than the literal's — the last line prints a `&str` value, which reads its length
// and not a NUL.
// ---
static SHARED: &[u8] = b"shared";
static TEXT: &str = "shared";

fn main() {
    println!("{}", ("shared".as_bytes().as_ptr() as usize == b"shared".as_ptr() as usize) as i32);
    println!("{}", ("shared".as_bytes().as_ptr() as usize == SHARED.as_ptr() as usize) as i32);
    println!("{}", (b"shared!".as_ptr() as usize == b"shared".as_ptr() as usize) as i32);
    println!("{}", (b"shared\0".as_ptr() as usize == b"shared".as_ptr() as usize) as i32);
    println!("{}", (b"shared\0".as_ptr() as usize == "shared".as_bytes().as_ptr() as usize) as i32);
    println!("{} {}", TEXT, SHARED.len());
}
