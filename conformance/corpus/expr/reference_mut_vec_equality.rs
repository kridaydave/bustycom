// kind = "pass"
// stdout = "same=true la=3 lb=3\nafter=4\n"
// exit = 0
// ---
// A `&mut` reference pair over an owning pointee: `&mut T` coerces to `&T` on the
// comparison's path, and the pointee is compared through the storage both sides
// name, so neither vector is copied into a second owner. The lengths printed after
// the comparison are what a cut would break — a value read leaves `la=0` — and the
// push after it is what a write into freed memory would break.
fn f(a: &mut Vec<u8>, b: &mut Vec<u8>) -> bool {
    a == b
}

fn main() {
    let mut a: Vec<u8> = vec![1, 2, 3];
    let mut b: Vec<u8> = vec![1, 2, 3];
    let r = f(&mut a, &mut b);
    println!("same={} la={} lb={}", r, a.len(), b.len());
    a.push(9);
    println!("after={}", a.len());
}
