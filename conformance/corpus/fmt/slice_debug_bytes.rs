// kind = "pass"
// stdout = "[1, 2, 3]\n[104, 105, 33]\n[2, 3]\n[1, 2, 3]\n[255, 0, 128, 65]\n[1, 2, 3]\n"
// exit = 0
//
// A `&[u8]` is a slice, not text: `{:?}` prints the element list rustc prints
// for any slice, over the parameter, `str::as_bytes()`, a subslice, a
// `&mut [u8]` and bytes that are not UTF-8 at all. Reading a slice as text
// printed a quoted, escaped, lossy rendering of bytes that are not a string —
// and a fixed `[u8; N]` refused where the slice lied.
// ---
fn show(b: &[u8]) {
    println!("{:?}", b);
}

fn main() {
    let v: Vec<u8> = vec![1u8, 2, 3];
    show(&v[..]);
    let s: &str = "hi!";
    println!("{:?}", s.as_bytes());
    let b: &[u8] = &v[..];
    println!("{:?}", &b[1..]);
    let mut m: Vec<u8> = vec![1u8, 2, 3];
    let r: &mut [u8] = &mut m[..];
    println!("{:?}", r);
    let n: [u8; 4] = [255u8, 0, 128, 65];
    println!("{:?}", n);
    let a: [u8; 3] = [1u8, 2, 3];
    println!("{:?}", a);
}
