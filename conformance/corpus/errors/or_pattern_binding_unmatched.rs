// kind = "error"
// code = "E0408"
// ---
//
// Two alternatives that bind different names: neither set contains the other, so
// both are reported, and rustc's first is the name this build names first too.
fn main() {
    let o = Some(1);
    match o {
        Some(x) | Some(y) => println!("{}", x),
        None => {}
    }
}
