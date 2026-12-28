// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// ---
// A closure passed to a generic `FnOnce(&[u8]) -> &T` parameter returns a
// `&str`, which settles the method's `T: ?Sized` rather than reporting
// `expected &{generic}, found &str`.
trait Read {
    fn parse<T, F>(&mut self, f: F) -> i32
    where
        T: ?Sized,
        F: FnOnce(&[u8]) -> &T;
}
struct R;
impl Read for R {
    fn parse<T, F>(&mut self, _f: F) -> i32
    where
        T: ?Sized,
        F: FnOnce(&[u8]) -> &T,
    {
        1
    }
}
fn main() {
    let mut r = R;
    let n = r.parse(|bytes| unsafe { core::str::from_utf8_unchecked(bytes) });
    println!("{}", n);
}
