// kind = "pass"
// stdout = "5 5\ntxt \"txt\"\nw6\nPair { v: 8 }\ninner\n"
// exit = 0
//
// A `Box<T>` printed as itself: `Box`'s own `Debug` and `Display` forward to the
// pointee, so a box of a number prints `5`, a box of a `String` prints its text,
// a box of a type with `Display` prints what that type writes, and a box of a
// derived `Debug` struct prints the struct. Printing the address, refusing the
// format, or reading the pointee out of the box as a second owner are the three
// answers this case is written to tell apart: the last one aborts on the second
// `free`, and the other two print different bytes.
//
// The last line reads a `String` field through a boxed struct, so the pointee's
// own buffer is walked while the box still owns it.
// ---
struct Text {
    v: i64,
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "w{}", self.v)
    }
}

#[derive(Debug)]
struct Pair {
    v: i64,
}

struct Holder {
    name: String,
}

fn main() {
    let n = Box::new(5_i64);
    println!("{} {:?}", n, n);
    let s = Box::new(String::from("txt"));
    println!("{} {:?}", s, s);
    let t = Box::new(Text { v: 6 });
    println!("{}", t);
    let p = Box::new(Pair { v: 8 });
    println!("{:?}", p);
    let h = Box::new(Holder { name: String::from("inner") });
    println!("{}", h.name);
}
