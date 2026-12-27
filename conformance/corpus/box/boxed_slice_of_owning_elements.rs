// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// A boxed slice of an element that owns storage (`Box<[String]>`) releases each
// element before freeing its block; the drop glue had refused this shape by name.
// ---
fn main() {
    let b: Box<[String]> = Box::new([String::from("a"), String::from("b")]);
    println!("{}", b.len());
}
