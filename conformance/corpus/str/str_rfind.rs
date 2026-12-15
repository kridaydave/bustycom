// kind = "pass"
// stdout = "Some(3) None\nSome(3) None\nSome(2) Some(0)\nNone Some(0)\nSome(5) Some(6)\nSome(5)\n[src] [lib.rs]\n"
// exit = 0
//
// `str::rfind` — the byte index of the **last** occurrence, `syn`'s
// `lit.rs:1399` shape (`s.rfind('"')`). Same `Option<usize>` and same pattern
// position as `find`, walked from the far end: an empty pattern is found at the
// length, an absent one is `None`, and the multi-byte scalars answer an index into
// bytes rather than scalars, which is what a caller slicing around the answer
// needs.
// ---
struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    fn last(&self, ch: char) -> Option<usize> {
        self.rest.rfind(ch)
    }
}

fn main() {
    let cursor = Cursor { rest: "a-b-c" };
    let dash = '-';
    println!("{:?} {:?}", cursor.last(dash), cursor.last('z'));
    println!("{:?} {:?}", "banana".rfind("an"), "banana".rfind("x"));
    println!("{:?} {:?}", "abc".rfind('c'), "abc".rfind('a'));
    println!("{:?} {:?}", "".rfind('a'), "".rfind(""));
    println!("{:?} {:?}", "a€b€".rfind('€'), "😀ab😀".rfind('😀'));
    let owned = String::from("xx-yy-z");
    let dash_ref = '-';
    println!("{:?}", owned.rfind(dash_ref));
    let path = "src/lib.rs";
    match path.rfind('/') {
        Some(at) => println!("[{}] [{}]", &path[..at], &path[at + 1..]),
        None => println!("noslash"),
    }
}
