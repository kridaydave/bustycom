// kind = "pass"
// stdout = "t 4\nt 4\ndone\n"
// exit = 0
//
// TLDR: a tuple inside a `Some` payload is bound element by element out of the
// borrow, so the `String` element and the option's own copy are one buffer.
//
// `Some((a, b))` matches a tuple payload through the payload local, and behind a
// reference that local is the tuple's address: the `String` element binds a
// borrow of the tuple's field and the `i32` element copies. Bound by value, the
// tuple was copied out of the option whole, the element locals owned the copied
// header, and the buffer went back to the allocator twice — once at the end of
// the arm and once at the end of `main`. Output is right under that defect, so
// the case reads both elements twice and checks the exit code.
// ---
fn main() {
    let o: Option<(String, i32)> = Some((String::from("t"), 4));
    match &o {
        Some((a, b)) => {
            println!("{a} {b}");
            println!("{a} {b}");
        }
        None => println!("none"),
    }
    println!("done");
}
