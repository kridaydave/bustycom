// kind = "pass"
// stdout = "3\nabc\n"
// exit = 0
//
// `chars()` is a method taking `&self`: building the iterator borrows the text
// and leaves the binding whole. The checker's probe for `chars` read the
// receiver as a value, which marked a non-`Copy` `String` moved, and the use
// after it was E0382 on a program rustc compiles.
// ---
fn main() {
    let s = String::from("abc");
    let chars = s.chars();
    println!("{}", s.len());
    println!("{}", s);
    let _ = chars;
}
