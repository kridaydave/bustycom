// kind = "pass"
// stdout = "true false\n"
// exit = 0
//
// The field of a cursor the caller passed by reference: the place walks one more
// deref before the field, and the pattern is still the scalar's own bytes.
// ---
struct Cursor<'a> {
    rest: &'a str,
}

fn starts(cursor: &Cursor<'_>, ch: char) -> bool {
    cursor.rest.starts_with(ch)
}

fn main() {
    let cursor = Cursor { rest: "abc" };
    let a = 'a';
    println!("{} {}", starts(&cursor, a), starts(&cursor, 'z'));
}
