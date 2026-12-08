// kind = "pass"
// stdout = "first 2\nafter\n"
// exit = 0
//
// `match *b` whose arm binds a `Copy` payload copies out of the box: the box keeps
// its value, so reading it again afterwards is not a second release.
// ---
enum E {
    A(i64),
    Nothing,
}

fn main() {
    let b = Box::new(E::A(2));
    match *b {
        E::A(x) => println!("first {}", x),
        E::Nothing => println!("none"),
    }
    let m = *b;
    println!("after");
}
