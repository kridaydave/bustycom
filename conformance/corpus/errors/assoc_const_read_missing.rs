// kind = "error"
// code = "E0599"
//
// A constant read through a type that no impl provides.
// ---
trait Int {
    const M: usize;
}

impl Int for u8 {
    const M: usize = 3;
}

fn main() {
    println!("{}", u8::Q);
}
