// kind = "error"
// code = "E0599"
//
// The pattern fix accepts a `char` where a text kernel takes one; it must not make
// `starts_with` a method of everything. An `{integer}` has no such method in either
// compiler, and both refuse the call by name rather than reaching the byte kernels
// with a receiver that is not text.
//
// ---
fn main() {
    let n = 5;
    let ch = 'a';
    println!("{}", n.starts_with(ch));
}
