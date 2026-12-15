// kind = "pass"
// stdout = "same=true len=3 differs=false\n"
// exit = 0
// ---
// A reference pair over an owning type compares the pointees and must not read
// either one as a value: a value read of a non-`Copy` place is a cut, so the
// comparison would free the vector the caller still holds and `a.len()` would
// read `0`. rustc prints `len=3`, and this case prints the length after the
// comparison to hold that.
fn same(a: &Vec<u8>, b: &Vec<u8>) -> bool {
    a == b
}

fn main() {
    let a: Vec<u8> = vec![1, 2, 3];
    let b: Vec<u8> = vec![1, 2, 3];
    let c: Vec<u8> = vec![1, 2, 4];
    println!("same={} len={} differs={}", same(&a, &b), a.len(), same(&a, &c));
}
