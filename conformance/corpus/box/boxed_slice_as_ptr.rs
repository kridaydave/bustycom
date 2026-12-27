// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `Box<[T]>::as_ptr` reads the boxed slice's data word; syn's `TokenBuffer::begin`
// takes `self.entries.as_ptr()`.
// ---
fn main() {
    let v = vec![7u8, 8];
    let b: Box<[u8]> = v.into_boxed_slice();
    let p = b.as_ptr();
    println!("{}", unsafe { *p });
}
