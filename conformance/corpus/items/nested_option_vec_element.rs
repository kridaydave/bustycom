// kind = "pass"
// stdout = "[Some(1), None, Some(3)] 3\n[Some(\"a\"), None]\ndone\n"
// exit = 0
//
// TLDR: a vector of options is a vector — an `Option` element sits in the buffer at
// the option's own stride, and the release walks the tags.
//
// The same representation question one level sideways: a vector's element could not
// be an `Option` either, so `Vec<Option<u8>>` — the bar item for aggregate elements
// — was refused. With the payload row in place the element is the option's layout,
// which is a tag beside a payload of its own; the `Vec<Option<String>>` beside it
// is the shape that would free a buffer twice if the element were copied rather
// than moved out of the buffer, so it is printed and dropped in the same program.
// ---
fn main() {
    let v: Vec<Option<u8>> = vec![Some(1), None, Some(3)];
    println!("{:?} {}", v, v.len());
    let w: Vec<Option<String>> = vec![Some(String::from("a")), None];
    println!("{:?}", w);
    println!("done");
}
