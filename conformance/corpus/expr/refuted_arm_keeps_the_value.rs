// kind = "pass"
// stdout = "other [x] 8\npair [y] 3\nother [x] 8\n"
// exit = 0
//
// An arm that is *refuted* must not have taken anything. `(s, 7)` against
// `(String, i32)` binds `s` and then tests the second element; when the test fails,
// rustc's arm after it still sees both elements, because nothing was moved. This
// build bound — and emptied the scrutinee's slot — before the test, so the arm that
// did match read an empty string: three rows here, all of which replaced a real
// buffer with `""` before the lowering tested a pattern before binding it.
//
// `other [x] 8` is the tuple, `pair [y] 3` binds both elements of the arm that
// matches, and the third row is the same shape through an enum variant, which moved
// its field into a copy of its own.
// ---
enum Boxed {
    Pair((String, i32)),
    Empty,
}

fn main() {
    let tuple = (String::from("x"), 8);
    match tuple {
        (s, 7) => println!("seven [{}]", s),
        (s, n) => println!("other [{}] {}", s, n),
    }
    let both = (String::from("y"), 3);
    match both {
        (s, 7) => println!("seven [{}]", s),
        (s, n) => println!("pair [{}] {}", s, n),
    }
    let boxed = Boxed::Pair((String::from("x"), 8));
    match boxed {
        Boxed::Pair((s, 7)) => println!("seven [{}]", s),
        Boxed::Pair((s, n)) => println!("other [{}] {}", s, n),
        Boxed::Empty => println!("empty"),
    }
}
