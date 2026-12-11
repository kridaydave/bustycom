// A fat raw pointer: `&[u8; N] as *const [u8]` keeps the length word, and
// `&*` over it is the slice value itself.
pub fn len_of(s: &[u8]) -> usize { s.len() }
pub fn main() {
    let arr = [104u8, 105, 33];
    let p: *const [u8] = &arr;
    println!("{}", len_of(unsafe { &*p }));
    let q = &arr[..] as *const [u8];
    println!("{}", len_of(unsafe { &*q }));
    let r: &[u8] = &arr[..];
    let q2 = r as *const [u8];
    println!("{}", len_of(unsafe { &*q2 }));
}
