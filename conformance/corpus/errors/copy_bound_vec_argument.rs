// kind = "error"
// code = "E0277"
//
// The same obligation with a vector argument: a `Vec<u8>` owns its buffer and
// is moved into the call, which is what `T: Copy` forbids.
// ---
fn g<T: Copy>(x: T) -> T {
    x
}

fn main() {
    let v: Vec<u8> = Vec::new();
    let w = g(v);
    println!("{}", w.len());
}
