// kind = "pass"
// stdout = "[] true\nTokenStream []\n0 Some(0) true\n"
// exit = 0
//
// The empty `TokenStream` is the only stream a program can hold — every producer of
// a non-empty one crosses the bridge — and rustc answers it without the bridge, so
// these four lines are rustc's own answers and this build's. A stream that printed
// anything but nothing, or an iterator that claimed a length it did not have, would
// be a fabricated value inside a program that compiled.
// ---
extern crate proc_macro;

fn main() {
    let stream = proc_macro::TokenStream::new();
    println!("[{}] {}", stream, stream.is_empty());
    println!("{:?}", stream);
    let mut tokens = stream.into_iter();
    let (low, high) = tokens.size_hint();
    println!("{:?} {:?} {}", low, high, tokens.next().is_none());
}
